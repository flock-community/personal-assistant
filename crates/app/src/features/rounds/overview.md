The assistant runs tasks for you in the background and posts each answer in a new conversation. A task only reads and writes to you, unless you let it change something.

- **Latest developments** is built in. While you are idle, it reads your changed Vault notes, their open checkboxes and the next day's calendar, and writes itself a short brief that it reads in your next conversation.
- **One thing off the list** is built in and off until you switch it on. Once a day it picks one thing to work on and tells you about it in a sentence.
- **Your own tasks** run once, every hour, day or week, on a new mail that matches a Gmail query, or on new Latest developments. Give one a name, or it goes by the start of what it does.
- **What a task reads**: what Latest developments reads, and Gmail only when you let that task read it.
- **What a task may change**: nothing, unless you choose otherwise for that task. It can ask for changes to your notes and tasks, which wait for your approval in its conversation. It can also merge Syncthing conflicts itself when no line is lost: every line of both versions stays, and the copy goes to `.trash`. A conflict with two versions of one line always waits for you.
- **Run now** runs a task at once, also while it is off or in the quiet hours.
- **Disable** above (or the switch in the Features list) stops every task, and **Enable** starts them again. Nothing runs in the quiet hours.
- **In the menu**: while it is on, Scheduled tasks has a row of its own in the menu, with your tasks, the built-in ones and the quiet hours.
- **A reply comes first**: a task gives way as soon as you start a conversation, waits until you are idle by default, and tries again later, up to 10 times. A run missed while the laptop slept runs once you have been idle for 5 minutes.
