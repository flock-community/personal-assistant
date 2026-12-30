Read the mail of accounts at other services than Gmail in the Mail tab, next to Gmail or without it. It works with every service that offers IMAP with a password. In a conversation the assistant can look a mail up when you ask. Every such lookup asks for an Approval that names the account.

## Add an account

1. Get a password for it. If the service offers app passwords, make one for the assistant. You can withdraw it at the service without changing your own password.
2. Under Settings here, enter a short name, the address, the server and the password, and press **Save**. The assistant logs in once and keeps the account only when the server takes the password.
3. Restart the backend. The account is then in the Mail tab.

| Service | Server | Password |
| --- | --- | --- |
| Fastmail | `imap.fastmail.com` | An app password: Settings, Privacy & Security |
| iCloud | `imap.mail.me.com` | An app-specific password, from account.apple.com |
| mailbox.org | `imap.mailbox.org` | An app password if you made one, else your own |
| GMX | `imap.gmx.com` | Switch IMAP on in the settings of GMX first |
| Soverin | `imap.soverin.net` | The password of the mailbox |
| Zoho | `imap.zoho.com` or `imap.zoho.eu` | Switch IMAP on first; an app password with two-step sign-in |

For another service, look for "IMAP" in its help pages. The assistant uses port 993 with TLS.

**Outlook.com and Microsoft 365 do not work.** Microsoft takes only its own sign-in, not a password. For Gmail, use the Feature Gmail.

## What it does not do

- **Background reading.** The Mail assist prefetch, the Mail Inbox Run, Latest developments and scheduled tasks that wait for a mail read Gmail only. A mail of these accounts is read when you open it, or when you approve a lookup.
- **Labels.** They are a part of Gmail.
- **The sender check.** Only Gmail says in a way the assistant can trust whether a sender is who they say. A sender in these accounts always shows as not confirmed.

## Remove an account

**Remove** under Settings works at once, without a restart. The password is deleted here, the Approvals you gave for the account are taken back, and the summaries, checks and draft replies made for its mail are deleted. Conversations and Disclosures stay. Withdraw an app password at the service too. A name is not used a second time, so an old Approval or mail never points at another mailbox. To change a password, remove the account and add it again under another name.
