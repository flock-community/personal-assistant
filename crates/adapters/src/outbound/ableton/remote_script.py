# The Remote Script of the Personal Assistant's Ableton Feature (ADR 0098).
#
# The Features page installs this file as Remote Scripts/PersonalAssistant/__init__.py in Live's User Library, and
# Live loads it once the user picks PersonalAssistant as a Control Surface. It listens on loopback only and speaks
# one JSON object per line. Every request is handled inside update_display, which Live calls on its main thread
# about every 100 ms, so no call of Live's API ever runs on another thread.
#
# It adds to the set and never removes: it sets the tempo, and adds a track with a name, the devices it loads onto it
# from Live's browser and the parameters it sets on them. No command names a track that is already in the set, so
# nothing the user made can be loaded over. It reads no clip, no audio and no file.
#
# Outside Live there is no _Framework: the functions below the class are then tested on their own
# (test_remote_script.py).
from __future__ import absolute_import

import json
import re
import socket
import traceback

try:
    from _Framework.ControlSurface import ControlSurface
except ImportError:
    ControlSurface = object

HOST = "127.0.0.1"
PORT = 19745
# The backend compares this with the VERSION of the script it ships: a Live that still runs an older one is told to
# start again. Raise it with every change to the commands or the link.
VERSION = 4
# A request is one short line; a connection that sends more than this without ending a line is dropped.
MAX_REQUEST_BYTES = 1000000

BROWSER_ROOTS = ("instruments", "drums", "audio_effects")
# How many raw values of a parameter are tried to find the one whose display is closest to the value asked for.
SAMPLES = 200
# Units of a parameter's display, as a factor of the base unit, so "1.2 s" matches "1200 ms".
UNITS = {"ms": 0.001, "s": 1.0, "hz": 1.0, "khz": 1000.0, "%": 1.0, "db": 1.0}
# Words a parameter is also asked by: "Filter Frequency" finds "Filter Freq".
WORDS = {"frequency": "freq", "cutoff": "freq", "resonance": "reso", "res": "reso", "envelope": "env", "amount": "amt"}
# Words that only say where a parameter is, left out when no parameter holds them all: "Filter Frequency" finds
# Drift's "LP Freq".
VAGUE = ("filter", "env", "amp", "main")
NUMBER = re.compile(r"([-+]?(?:\d+\.?\d*|\.\d+)|[-+]?inf)\s*(khz|hz|ms|s|%|db)?", re.IGNORECASE)


def create_instance(c_instance):
    return PersonalAssistant(c_instance)


class PersonalAssistant(ControlSurface):
    def __init__(self, c_instance):
        ControlSurface.__init__(self, c_instance)
        self._server = None
        self._clients = {}
        try:
            server = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
            server.bind((HOST, PORT))
            server.listen(4)
            server.setblocking(False)
            self._server = server
            self.log_message("PersonalAssistant: listening on %s:%d" % (HOST, PORT))
            self.show_message("Personal Assistant: connected")
        except Exception:
            self.log_message("PersonalAssistant: could not listen\n" + traceback.format_exc())

    def disconnect(self):
        for conn in list(self._clients):
            self._drop(conn)
        if self._server is not None:
            try:
                self._server.close()
            except Exception:
                pass
            self._server = None
        ControlSurface.disconnect(self)

    def update_display(self):
        ControlSurface.update_display(self)
        try:
            self._poll()
        except Exception:
            self.log_message("PersonalAssistant: poll failed\n" + traceback.format_exc())

    # --- transport -------------------------------------------------------

    def _drop(self, conn):
        self._clients.pop(conn, None)
        try:
            conn.close()
        except Exception:
            pass

    def _poll(self):
        if self._server is None:
            return
        while True:
            try:
                conn, _ = self._server.accept()
            except OSError:
                break
            conn.setblocking(False)
            self._clients[conn] = b""
        for conn in list(self._clients):
            try:
                data = conn.recv(65536)
            except BlockingIOError:
                continue
            except OSError:
                self._drop(conn)
                continue
            if not data:
                self._drop(conn)
                continue
            buffer = self._clients[conn] + data
            while b"\n" in buffer:
                line, buffer = buffer.split(b"\n", 1)
                if not line.strip():
                    continue
                request = _request(line)
                if request is None:
                    self._drop(conn)
                    buffer = b""
                    break
                reply = json.dumps(self._handle(request)).encode("utf-8") + b"\n"
                try:
                    conn.settimeout(5.0)
                    conn.sendall(reply)
                    conn.setblocking(False)
                except OSError:
                    self._drop(conn)
                    buffer = b""
                    break
            if len(buffer) > MAX_REQUEST_BYTES:
                self._drop(conn)
            elif conn in self._clients:
                self._clients[conn] = buffer

    def _handle(self, request):
        try:
            command = getattr(self, "_cmd_" + str(request.get("cmd", "")), None)
            if command is None:
                return {"ok": False, "error": "unknown"}
            return {"ok": True, "result": command(request)}
        except LookupError:
            return {"ok": False, "error": "not-found"}
        except Exception:
            self.log_message("PersonalAssistant: command failed\n" + traceback.format_exc())
            return {"ok": False, "error": "failed"}

    # --- commands --------------------------------------------------------

    def _cmd_ping(self, request):
        app = self.application()
        return {
            "live": "%d.%d.%d"
            % (app.get_major_version(), app.get_minor_version(), app.get_bugfix_version()),
            "script": VERSION,
        }

    def _cmd_library(self, request):
        """What Live can load, by the names its browser lists, and the tempo and the track names of the open set."""
        song = self.song()
        browser = self.application().browser
        result = {"tempo": song.tempo, "tracks": [track.name for track in song.tracks]}
        for root in BROWSER_ROOTS:
            children = getattr(browser, root).children
            result[root] = [child.name for child in children if child.is_loadable and not child.is_folder]
        return result

    def _cmd_set_tempo(self, request):
        self.song().tempo = float(request["bpm"])
        return {"tempo": self.song().tempo}

    def _cmd_add_track(self, request):
        """Adds a MIDI track at the end with its name, and loads each device onto it in order: for each, whether it
        was loaded, and what its settings now show. The track is the one made here, never one of the set's."""
        song = self.song()
        self._undo_step(song, "begin_undo_step")
        try:
            song.create_midi_track(-1)
            track = song.tracks[len(song.tracks) - 1]
            if request.get("name"):
                track.name = str(request["name"])
            song.view.selected_track = track
            devices = [self._load(track, device) for device in request.get("devices") or []]
            return {"name": track.name, "devices": devices}
        finally:
            self._undo_step(song, "end_undo_step")

    def _undo_step(self, song, name):
        """One undo in Live takes the whole track back, where Live has undo steps for a script."""
        try:
            getattr(song, name)()
        except Exception:
            pass

    def _load(self, track, device):
        try:
            item = self._find(device["path"])
            if not item.is_loadable:
                raise LookupError(item.name)
            before = len(track.devices)
            self.application().browser.load_item(item)
            result = {"loaded": True}
            settings = device.get("settings") or []
            if settings and len(track.devices) > before:
                result.update(self._configure(track.devices[len(track.devices) - 1], settings))
            return result
        except LookupError:
            return {"loaded": False, "error": "not-found"}
        except Exception:
            self.log_message("PersonalAssistant: load failed\n" + traceback.format_exc())
            return {"loaded": False, "error": "failed"}

    # --- settings --------------------------------------------------------

    def _configure(self, device, settings):
        """Sets each [parameter, value] on the device: what each now shows, and the names it does not have."""
        applied, unknown = [], []
        for name, value in settings:
            parameter = _parameter(device, str(name))
            if parameter is None or not parameter.is_enabled:
                unknown.append(str(name))
                continue
            target = _value(parameter, str(value))
            if target is None:
                takes = ""
                if parameter.is_quantized:
                    takes = " (it takes %s)" % ", ".join(str(item) for item in parameter.value_items)
                unknown.append("%s %s%s" % (parameter.name, value, takes))
                continue
            parameter.value = target
            applied.append({"asked": str(name), "parameter": parameter.name, "shows": _shows(parameter)})
        result = {"applied": applied}
        if unknown:
            result["unknown"] = unknown
            result["parameters"] = [p.name for p in device.parameters][1:41]
        return result

    # --- browser ---------------------------------------------------------

    def _find(self, path):
        """The browser item at `path`: a root, then the name of a child at each step, compared without case."""
        if not path or path[0] not in BROWSER_ROOTS:
            raise LookupError("root")
        item = getattr(self.application().browser, path[0])
        for name in path[1:]:
            wanted = str(name).lower()
            for child in item.children:
                if child.name.lower() == wanted:
                    item = child
                    break
            else:
                raise LookupError(name)
        return item


def _request(line):
    """The JSON object of the line, else None: a web page can reach the port too, but its HTTP request line is none."""
    try:
        request = json.loads(line.decode("utf-8"))
    except Exception:
        return None
    return request if isinstance(request, dict) else None


def _words(name):
    words = re.findall(r"[a-z0-9]+", name.lower())
    return [WORDS.get(word, word) for word in words]


def _parameter(device, name):
    """The device's parameter by its name, compared without case or punctuation; else the first whose name holds
    every word asked for, such as Attack in Env 1 Attack; else every word but those that only say where it is."""
    wanted = _words(name)
    parameters = list(device.parameters)
    for parameter in parameters:
        if wanted and _words(parameter.name) == wanted:
            return parameter
    for words in (wanted, [word for word in wanted if word not in VAGUE]):
        for parameter in parameters:
            if words and all(word in _words(parameter.name) for word in words):
                return parameter
    return None


def _shows(parameter):
    try:
        return parameter.str_for_value(parameter.value)
    except Exception:
        return str(parameter.value)


def _number(text):
    """The first number of a display or of a value asked for, in the base unit of its unit: "1.2 kHz" is 1200."""
    match = NUMBER.search(text.replace(",", "."))
    if match is None:
        return None
    number = float(match.group(1))
    unit = (match.group(2) or "").lower()
    return number * UNITS.get(unit, 1.0)


def _value(parameter, text):
    """The raw value whose display is closest to the text: an item by its name for a parameter of steps, such as a
    filter type, else by the number the parameter shows."""
    if parameter.is_quantized:
        items = [str(item) for item in parameter.value_items]
        for index, item in enumerate(items):
            if item.strip().lower() == text.strip().lower():
                return parameter.min + index
    wanted = _number(text)
    if wanted is None:
        return None
    low, high = parameter.min, parameter.max
    if not parameter.is_quantized and "%" in text and "%" not in parameter.str_for_value(high):
        # A share of a range the device shows without a unit, such as Drift's LP Reso from 0 to 1.25.
        return low + (high - low) * min(max(wanted / 100.0, 0.0), 1.0)

    def distance(raw):
        shown = _number(parameter.str_for_value(raw))
        return abs(shown - wanted) if shown is not None else float("inf")

    if parameter.is_quantized:
        best = min(range(int(low), int(high) + 1), key=distance)
        return best if distance(best) != float("inf") else None
    step = (high - low) / SAMPLES
    raws = [low + step * i for i in range(SAMPLES + 1)]
    best = min(raws, key=distance)
    if distance(best) == float("inf"):
        return None
    # The display is monotonic near the best sample, so the distance has one low between its neighbours.
    left, right = max(low, best - step), min(high, best + step)
    for _ in range(40):
        a, b = left + (right - left) / 3, right - (right - left) / 3
        if distance(a) <= distance(b):
            right = b
        else:
            left = a
    refined = (left + right) / 2
    return refined if distance(refined) <= distance(best) else best
