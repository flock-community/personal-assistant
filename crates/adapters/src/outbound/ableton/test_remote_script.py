# Tests of the Remote Script's link and of how it finds a parameter and a value (ADR 0098), against stand-ins for
# Live's parameters.
# Live is not needed:
#
#   python -m unittest discover -s crates/adapters/src/outbound/ableton
import json
import socket
import unittest

import remote_script
from remote_script import PersonalAssistant, _number, _parameter, _value


class Parameter(object):
    """A parameter as Live gives it: a raw value between min and max, and the text Live shows for a raw value."""

    def __init__(self, name, low=0.0, high=1.0, shows=None, items=None, enabled=True):
        self.name = name
        self.min = low
        self.max = high
        self.value = low
        self.is_enabled = enabled
        self.is_quantized = items is not None
        self.value_items = items or []
        self._shows = shows or (lambda raw: "%.2f" % raw)

    def str_for_value(self, raw):
        if self.is_quantized:
            return self.value_items[int(raw - self.min)]
        return self._shows(raw)


class Device(object):
    def __init__(self, *parameters):
        self.parameters = [Parameter("Device On")] + list(parameters)


def time_shown(raw):
    """An envelope time from 1 ms to 10 s on a curve, shown in ms below a second, as Live does."""
    ms = 10.0 ** (raw * 4)
    return "%.2f s" % (ms / 1000) if ms >= 1000 else "%.1f ms" % ms


class FindingAParameter(unittest.TestCase):
    def setUp(self):
        self.device = Device(
            Parameter("Env 1 Attack"), Parameter("Env 2 Attack"), Parameter("LP Freq"), Parameter("LP Reso"),
            Parameter("Dry/Wet"),
        )

    def found(self, name):
        parameter = _parameter(self.device, name)
        return parameter.name if parameter else None

    def test_by_its_name_without_case_or_punctuation(self):
        self.assertEqual(self.found("dry wet"), "Dry/Wet")
        self.assertEqual(self.found("ENV 2 ATTACK"), "Env 2 Attack")

    def test_by_the_first_name_that_holds_every_word(self):
        self.assertEqual(self.found("Attack"), "Env 1 Attack")

    def test_by_another_word_for_it_and_without_the_words_that_only_say_where_it_is(self):
        self.assertEqual(self.found("Resonance"), "LP Reso")
        self.assertEqual(self.found("Filter Frequency"), "LP Freq")
        self.assertEqual(self.found("Cutoff"), "LP Freq")

    def test_none_for_a_name_the_device_does_not_have(self):
        self.assertIsNone(self.found("Zzz"))
        self.assertIsNone(self.found(""))
        self.assertIsNone(self.found("Filter"), "a word that only says where it is names no parameter")


class ReadingANumber(unittest.TestCase):
    def test_in_the_base_unit_of_its_unit(self):
        self.assertAlmostEqual(_number("1.2 kHz"), 1200.0)
        self.assertAlmostEqual(_number("5 ms"), 0.005)
        self.assertAlmostEqual(_number("1,5 s"), 1.5)
        self.assertEqual(_number("-18 dB"), -18.0)
        self.assertEqual(_number("30 %"), 30.0)
        self.assertEqual(_number("-inf dB"), float("-inf"))

    def test_none_without_a_number(self):
        self.assertIsNone(_number("Highpass"))


class FindingAValue(unittest.TestCase):
    def test_the_raw_value_whose_display_is_the_number_asked_for_in_any_unit(self):
        attack = Parameter("Attack", shows=time_shown)
        for asked, seconds in (("5 ms", 0.005), ("1.2 s", 1.2), ("1200 ms", 1.2), ("2", 2.0)):
            shown = _number(time_shown(_value(attack, asked)))
            self.assertAlmostEqual(shown, seconds, delta=seconds * 0.05, msg=asked)

    def test_the_end_of_the_range_for_a_number_beyond_it(self):
        attack = Parameter("Attack", shows=time_shown)
        self.assertAlmostEqual(_value(attack, "60 s"), 1.0, places=2)

    def test_a_share_of_the_range_for_a_percentage_the_device_shows_without_a_unit(self):
        resonance = Parameter("LP Reso", low=0.0, high=1.25)
        self.assertAlmostEqual(_value(resonance, "40 %"), 0.5)
        self.assertAlmostEqual(_value(resonance, "400 %"), 1.25)

    def test_a_percentage_the_device_shows_as_one_is_found_by_its_number(self):
        mix = Parameter("Dry/Wet", shows=lambda raw: "%.0f %%" % (raw * 100))
        self.assertAlmostEqual(_value(mix, "25 %"), 0.25, places=2)

    def test_an_item_of_a_parameter_of_steps_by_its_name_or_its_number(self):
        kind = Parameter("Filter Type", low=0, high=2, items=["Lowpass", "Highpass", "Bandpass"])
        self.assertEqual(_value(kind, "highpass"), 1)
        voices = Parameter("Voices", low=0, high=3, items=["1", "2", "4", "8"])
        self.assertEqual(_value(voices, "4"), 2)

    def test_none_for_a_value_the_parameter_cannot_show(self):
        kind = Parameter("Filter Type", low=0, high=2, items=["Lowpass", "Highpass", "Bandpass"])
        self.assertIsNone(_value(kind, "Notch"))
        self.assertIsNone(_value(Parameter("Attack", shows=time_shown), "long"))


class Script(PersonalAssistant):
    def __init__(self, server):
        self._server = server
        self._clients = {}
        self.ran = []

    def log_message(self, message):
        pass

    def _cmd_run(self, request):
        self.ran.append(request["name"])


class TheLink(unittest.TestCase):
    def test_a_line_that_is_no_json_object_ends_the_connection_and_a_failing_command_does_not(self):
        server = socket.create_server(("127.0.0.1", 0))
        self.addCleanup(server.close)
        server.setblocking(False)
        script = Script(server)
        run = b'{"cmd": "run", "name": "page"}\n'
        for foreign in (b"POST / HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n", b"[]\n", b"\xff\n"):
            with self.subTest(foreign), socket.create_connection(server.getsockname(), timeout=5) as client:
                client.sendall(b'{"cmd": "zzz"}\n\n{"cmd": "run"}\n{"cmd": "run", "name": "ours"}\n' + foreign + run)
                script.ran = []
                script._poll()
                self.assertEqual(script.ran, ["ours"])
                self.assertEqual(script._clients, {})
                with client.makefile() as replies:
                    self.assertEqual(
                        [json.loads(reply) for reply in replies],
                        [
                            {"ok": False, "error": "unknown"},
                            {"ok": False, "error": "not-found"},
                            {"ok": True, "result": None},
                        ],
                    )


class OutsideLive(unittest.TestCase):
    def test_the_script_names_its_version_and_listens_on_loopback(self):
        self.assertEqual(remote_script.HOST, "127.0.0.1")
        self.assertIsInstance(remote_script.VERSION, int)


if __name__ == "__main__":
    unittest.main()
