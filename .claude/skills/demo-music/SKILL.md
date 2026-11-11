---
name: demo-music
description: Add the Personal Assistant demo song (Midnight Bossa Nova) as a music bed under a finished demo mp4, with no voice-over. The song starts at 0, its real ending lands on the last frame, and a stretch of its middle is skipped at a section change; a listening round picks the cut. Use after demo-video or tauri-demo-video produced an mp4, or when the user wants music under a demo or screencast of this app.
---

# demo-music: music bed under a demo video

The recording, captions and `-qp` encoding come from the `demo-video` and `tauri-demo-video` skills. This skill
only adds music to their finished mp4. It follows the music rules of teambalance-app's `feature-promo-video`
skill, without its voice-over and cards.

## Files

- `music/midnight-bossa-nova.mp3`: the song (zzave, made with Suno).
- `music/midnight-bossa-nova.json`: its beat times, loudness and end, written by `scripts/analyse.py`.
- `scripts/add-music.py`: puts the song under a demo mp4.
- `scripts/analyse.py`: for a new song, `uv run .claude/skills/demo-music/scripts/analyse.py <song.mp3>` writes the
  json next to it. Pass that json to `add-music.py --song`.

## Pipeline

1. **Candidates.** Writes three cut candidates as `<out>-cut<s>.mp4`:
   ```bash
   uv run .claude/skills/demo-music/scripts/add-music.py <demo.mp4> <demo-music.mp4>
   ```
2. **Listening round.** Send the user the candidates and ask which one flows best. Then run again with the chosen
   cut and delete the candidate files:
   ```bash
   uv run .claude/skills/demo-music/scripts/add-music.py <demo.mp4> <demo-music.mp4> --cut <s>
   ```
3. **Verify.** Check that the audio and video durations are equal (`ffprobe -show_entries stream=codec_type,duration`)
   and look at the last frame. Put the exact `--cut` in the PR or notes, so a regeneration needs no new round.

## Music rules

- **Start and end.** The song starts at 0, so its opening plays first, and its real ending (the trailing silence
  trimmed) lands on the last frame.
- **The cut.** From one beat to a beat a whole number of 8-beat phrases later, with a 0.3 s crossfade. The beats are
  tracked one by one (the song slows from 68 to 66 bpm). Candidates are ranked by a section change on both sides
  (spectral novelty) and sit within the first third of the video, after the opening phrase. In teambalance a late cut
  "did not flow" and an early one went unnoticed.
- **Length.** Whole phrases rarely fit exactly, so the last frame of the video is held for the rest: up to one phrase,
  about 3.6 s. The script re-encodes the video with the `to-mp4.sh` settings only when it holds a frame.
- **Level.** One level for the whole video, default -18 LUFS for the whole song (`--lufs`); the cut excerpt
  measures about 1.5 dB lower. With no voice there is no ducking and no per-part levels. For a level change, render
  short A/B variants and ask.
- A demo longer than the song (3:22) fails; the script does not loop the song.
