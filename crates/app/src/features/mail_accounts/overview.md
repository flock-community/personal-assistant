Read the mail of more accounts in the Mail tab, next to the one under the Feature Gmail or without it: a second Gmail account, or an account at another service. It works with every service that offers IMAP with a password. In a conversation the assistant can look a mail up when you ask. Every such lookup asks for an Approval that names the account.

You can search each account in the Mail tab. With the buttons there you archive a mail or report it as spam, and undo that. Each asks for an Approval, and works only where the server has the folder for it. The assistant cannot send or delete a mail.

## Add an account

1. Get a password for it. If the service offers app passwords, make one for the assistant. You can withdraw it at the service without changing your own password.
2. Under Settings here, enter a short name, the address, the server and the password, and press **Save**. The assistant logs in once and keeps the account only when the server takes the password.
3. Restart the backend. The account is then in the Mail tab.

| Service | Server | Password |
| --- | --- | --- |
| Gmail | `imap.gmail.com` | An app password, from myaccount.google.com/apppasswords. Google needs 2-Step Verification for it |
| Fastmail | `imap.fastmail.com` | An app password: Settings, Privacy & Security |
| iCloud | `imap.mail.me.com` | An app-specific password, from account.apple.com |
| mailbox.org | `imap.mailbox.org` | An app password if you made one, else your own |
| GMX | `imap.gmx.com` | Switch IMAP on in the settings of GMX first |
| Soverin | `imap.soverin.net` | The password of the mailbox |
| Zoho | `imap.zoho.com` or `imap.zoho.eu` | Switch IMAP on first; an app password with two-step sign-in |

For another service, look for "IMAP" in its help pages. The assistant uses port 993 with TLS.

The assistant signs in with the whole address. For iCloud, Apple names the part before the @ as the user name, and the whole address when that does not work. An iCloud account that takes only the part before the @ cannot be added.

**Outlook.com and Microsoft 365 do not work.** Microsoft takes only its own sign-in, not a password.

Connect your main Gmail account under the Feature Gmail: only that one has labels, background reading and the sender check. Add each other Gmail account here.

## What it does not do

- **Background reading.** The Mail assist prefetch, the Mail Inbox Run, Latest developments and scheduled tasks that wait for a mail read only the account under the Feature Gmail. A mail of these accounts is read when you open it, or when you approve a lookup.
- **Labels.** They are shown only for the account under the Feature Gmail.
- **The sender check.** It is done only for the account under the Feature Gmail. A sender in these accounts always shows as not confirmed.

## Change a password

When the server no longer takes the password, the Mail tab and this page say so. Enter the same short name, address and server under Settings with the new password, and press **Save**. The new password is tried first and then used at once, without a restart. Drafts and Approvals stay.

## Remove an account

**Remove** under Settings works at once, without a restart. The password is deleted here, the Approvals you gave for the account are taken back, and the summaries, checks and draft replies made for its mail are deleted. Conversations and Disclosures stay. Withdraw an app password at the service too. A name is not used a second time, so an old Approval or mail never points at another mailbox. To change only the password, keep the account and follow "Change a password" above.
