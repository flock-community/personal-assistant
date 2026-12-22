Gmail brings your mailbox into the assistant. The Mail tab lists your inbox and opens a mail, and in a conversation the assistant can look a mail up when you ask. Every lookup in a conversation asks for an Approval first, and each call is kept as a Disclosure.

It can change the labels of a mail, archive it and report it as spam, each only with your Approval. It cannot send or delete a mail.

To set it up, once:

1. In Google Cloud, create a project and [enable the Gmail API](https://console.cloud.google.com/apis/library/gmail.googleapis.com).
2. [Set up the consent screen](https://console.cloud.google.com/auth/audience) for external users, and press **Publish app**. While the app is in "Testing", Google ends the sign-in after 7 days.
3. [Create an OAuth client](https://console.cloud.google.com/auth/clients/create) of type "Desktop app" and download its JSON file.
4. Paste the content of that file under Settings here, and press **Connect Gmail**. Open the link that appears in a browser on the computer that runs the backend, and give access. Google warns that it has not verified the app: it is your own.
5. Turn Gmail on and restart the backend.

When Google stops accepting the sign-in, this page says so. **Connect again** repairs it, with no restart.

Credentials in the environment of the backend (`GMAIL_CLIENT_ID`, `GMAIL_CLIENT_SECRET`, `GMAIL_REFRESH_TOKEN`) win over what you enter here.
