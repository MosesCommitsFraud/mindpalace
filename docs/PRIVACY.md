# Privacy policy of the Mindpalace iPhone app

As of: 31 December 2026 · [Deutsche Fassung](DATENSCHUTZ.md)

## In short

Your entries stay on your iPhone. There is no account, no advertising and no analysis of how you use the app. We run no server that receives your entries. Data leaves the iPhone only when you share or export something, set up an AI or pair the app with a gateway.

## Who is responsible

Moritz Schäfer, reachable through [GitHub Issues](https://github.com/MosesCommitsFraud/mindpalace/issues). Issues are public: do not put anything confidential in them.

## What stays on the iPhone

The app stores entries, tasks, topics, people, reminders, attached photos and files, questions to the AI and your settings in its own area on the iPhone. This area is part of your iPhone backup, which includes iCloud Backup if you use it. Apple's privacy policy applies to that.

Keys and API keys are kept in this iPhone's keychain. They are not transferred to another device.

## AI

AI is off until you turn it on. You choose who processes your texts:

- **Apple's model:** runs on the iPhone. Nothing is sent.
- **Your own server:** the app sends the note or question, the chat so far, your topics, people and matching entries to the address you entered.
- **Through the gateway:** the same data goes through the gateway to the AI server its operator has set up.

With the last two, the recipient can read the data. The app asks for your permission once beforehand and names the recipient. You can turn this off at any time under **More › AI**. What the recipient does with the data is up to them. Ask them or read their privacy policy.

## Gateway and sync

A gateway is a server run by you or, for example, your company. Without pairing, the app uses none.

**Entries and files** are encrypted on the iPhone before they are sent. Only your devices have the key. The gateway's operator cannot read contents or file names.

**The operator sees** the names of your devices, your own name if you set it under "This is me", the times of connections, and the size, type and date of files. The operator is responsible for this data.

### Connection to the gateway

iPhone and gateway connect over an encrypted link using [iroh](https://www.iroh.computer).

- **If the gateway uses its own relay**, only that relay helps to connect and forwards traffic.
- **Otherwise** public servers of n0, the provider of iroh, help to set up the connection. They are located in Europe, the USA and the Asia-Pacific region. They process the IP address, a technical device identifier, and the time and amount of data transferred. They cannot read contents either. The legal basis is Art. 6(1)(b) GDPR: without this information the connection you asked for cannot be made.

## Dictation

The microphone is on only while you dictate. As you speak, the iPhone shows words it recognises itself. If the language for this is missing, iOS downloads it once from Apple.

The recording is sent encrypted to your gateway and from there, to be turned into text, to the speech model its operator has set up. The gateway does not store the recording. The iPhone deletes it as soon as the text has arrived or you discard it.

## Access iOS asks you about

| Access | Purpose |
|---|---|
| Camera | Scan the pairing code, attach photos to entries |
| Microphone | Dictation |
| Local network | Reach a gateway or AI server in your own network |
| Notifications | Reminders. The iPhone schedules them itself, without a server |

You can refuse any of these and change them in the iPhone's settings. The rest of the app keeps working.

## Sharing and export

"Share as a link" creates a link that contains its title, text, bullet points or subtasks, due date and priority. Anyone who has the link can read them. It cannot be revoked. The export file is not encrypted. You decide who receives either.

## Deleting

- **Single entries:** delete them, then remove them from the trash for good.
- **At the gateway:** **More › Devices › Delete everything on the gateway**.
- **On the iPhone:** delete the app. iOS may keep items in the keychain after that. Older backups contain your data until you delete them.

## Crash reports and App Store

The app contains no analytics or crash reporting services. If you allowed iOS to share analytics with app developers, Apple provides us with crash reports and usage figures. You can change this in the iPhone's settings under "Privacy & Security". If you test the app through TestFlight, Apple also passes your feedback and crash reports on to us.

## When you write to us

We take questions and requests through GitHub Issues. You need a GitHub account for that. We process your user name and message in order to reply (Art. 6(1)(f) GDPR). Both are public. You can edit your text there at any time or ask us to delete the issue. GitHub's own privacy policy applies to GitHub itself.

## Your rights

You have the right to access, rectification, erasure, restriction of processing, data portability and objection. You can also complain to a data protection authority. We can neither see nor delete your entries because we do not have them. For data on a gateway or AI server, contact its operator.

## Changes

When the app changes, we update this text. Earlier versions are in the [history on GitHub](https://github.com/MosesCommitsFraud/mindpalace/commits/master/docs/PRIVACY.md).
