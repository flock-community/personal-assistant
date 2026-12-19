-- Answer, Plan, Decide and Reflect start switched off (retired). A stored catalog never said whether the user wanted
-- them, so each is switched off unless a new Session or a Voice note starts in it.
UPDATE modes SET retired = 1
WHERE id IN ('ANSWER', 'PLAN', 'DECIDE', 'REFLECT')
  AND id NOT IN (SELECT session_mode FROM mode_defaults UNION SELECT voice_note_mode FROM mode_defaults);
