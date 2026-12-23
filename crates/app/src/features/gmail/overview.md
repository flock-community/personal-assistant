Gmail brings your mailbox into the assistant. The Mail tab lists your inbox and opens a mail, and in a conversation the assistant can look a mail up when you ask. Every lookup in a conversation asks for an Approval first, and each call is kept as a Disclosure.

It can change the labels of a mail, archive it and report it as spam, each only with your Approval. It cannot send or delete a mail.

There are two ways to connect it. You use one of them.

| | Google sign-in | App password |
| --- | --- | --- |
| Setup | A Google Cloud project of your own, about 10 steps | A few clicks |
| What Google allows with it | Reading, labels and sending | Everything, also deleting for good. It cannot be limited |
| Needs | | 2-Step Verification on your Google account |

With both, the assistant itself has no tool that sends or deletes mail. The difference is what someone could do who gets hold of the credential.

## App password

1. Turn on [2-Step Verification](https://myaccount.google.com/signinoptions/twosv) for your Google account, if it is off.
2. [Create an app password](https://myaccount.google.com/apppasswords). Google shows it once, as 16 letters. Google does not offer this for some work and school accounts, or with Advanced Protection.
3. Under Settings here, store your Gmail address and then the app password. The assistant tries it with Google before it keeps it. Do not enter the password of your Google account.
4. Turn Gmail on and restart the backend.

A change of your Google password ends every app password. This page then says so. Store a new one there; that needs no restart. To withdraw one, remove it on the same Google page.

## Google sign-in

1. In Google Cloud, create a project and [enable the Gmail API](https://console.cloud.google.com/apis/library/gmail.googleapis.com).
2. [Set up the consent screen](https://console.cloud.google.com/auth/audience) for external users, and press **Publish app**. While the app is in "Testing", Google ends the sign-in after 7 days.
3. [Create an OAuth client](https://console.cloud.google.com/auth/clients/create) of type "Desktop app" and download its JSON file.
4. Paste the content of that file under Settings here, and press **Connect Gmail**. Open the link that appears in a browser on the computer that runs the backend, and give access. Google warns that it has not verified the app: it is your own.
5. Turn Gmail on and restart the backend.

When Google stops accepting the sign-in, this page says so. **Connect again** repairs it, with no restart.

A client in the environment of the backend (`GMAIL_CLIENT_ID`, `GMAIL_CLIENT_SECRET`, `GMAIL_REFRESH_TOKEN`) wins over what you enter here.
