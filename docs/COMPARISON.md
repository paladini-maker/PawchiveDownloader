# How Pawchive Downloader compares

A look at the other tools people use to download from Pawchive (and from
Kemono, the site Pawchive is based on), made in November 2026 from each
project's own documentation and releases, and checked again on 11 December 2026. It shows where Pawchive Downloader stands and what it deliberately
leaves out.

The tools:

- **Pawchive Downloader** (this app, 2.3.0): desktop app for Windows, macOS
  and Linux, and an Android app built from the same code.
- **[Pawchive-Downloader](https://github.com/whyamihere773/Pawchive-Downloader)**
  by whyamihere773: Python desktop app for Pawchive, Cum.st, Telegram and
  other hosts. Its README says Kemono and Coomer support is "turned off for
  now".
- **[KToolBox](https://ktoolbox.readthedocs.io/)**: command line tool with a
  web interface, a Python API and an MCP service.
- **[Kemono-Downloader](https://github.com/Yuvi9587/Kemono-Downloader)** by
  Yuvi9587: Python desktop app for Kemono, Coomer, Pawchive and more, which
  now also downloads from Mega, Google Drive, Dropbox and GoFile. (Yuvi9587
  started a separate, newer app called Pawchive-Downloader in November 2026;
  it is not in the tables.)
- **[gallery-dl](https://codeberg.org/mikf/gallery-dl)**: general command line
  downloader with a Pawchive extractor. Its development moved from GitHub to
  Codeberg.
- **[kumono](https://github.com/APT37/kumono)**: Rust command line tool.
- **Pawchive File Ripper**: a userscript that zips one post in the browser.
- **[Pawchive Downloader for the browser](https://github.com/VoxDroid/PawchiveDownloader-BrowserExtension)**: this app's
  little sibling, an extension that works on the page you view and hands
  downloads to this app.

Legend: **Yes**, **Partly**, a short note, or **-** when the project's
documentation does not mention it (it may still exist).

## At a glance

Sizes are the Windows download of each project's latest release, checked on
2026-12-11 where the release page could be read (KToolBox's and kumono's
sizes are from 2026-11-19). Star counts are left out: they change every day
and could not all be checked on the same day.

|                  | This app                                           | whyamihere773                      | KToolBox              | Yuvi9587                                | gallery-dl          | kumono                |
| ---------------- | -------------------------------------------------- | ---------------------------------- | --------------------- | --------------------------------------- | ------------------- | --------------------- |
| Kind             | Desktop and Android app                            | Desktop app                        | CLI and web UI        | Desktop app                             | CLI                 | CLI                   |
| Windows download | **5.9 MB** zip (19 MB exe)                         | 388 MB zip                         | 43 MB zip             | 15 MB exe + 120 MB `_internal.rar`      | 22 MB exe, or pip   | 8 MB exe              |
| Installers       | Setup, MSI, portable, DMG, AppImage, deb, rpm, APK | Zip, tar.gz, Flatpak, Arch package | Zip per system, pip   | Exe and `_internal.rar`                 | pip, exe, Linux     | Binary, AUR, cargo    |
| Systems          | Windows, macOS (universal), Linux, Android         | Windows, Linux                     | Windows, macOS, Linux | Windows                                 | Any with Python     | Windows, macOS, Linux |
| Built with       | Rust and Svelte (Tauri)                            | Python, PySide6 and QML            | Python and TypeScript | Python (Qt)                             | Python              | Rust                  |
| Sites            | Pawchive, Kemono, Coomer                           | Pawchive, Cum.st, Telegram, others | Pawchive              | Kemono, Coomer, Pawchive, Bunkr, others | Hundreds            | Kemono, Coomer        |
| Latest release   | 2.3.0, 2026-12-06                                  | 1.5.3, 2026-12-11                  | 1.1.0, 2026-11-30     | 10.01, 2026-10-12                       | 1.32.22, 2026-12-04 | 0.77.1, 2026-09-12    |
| License          | MIT (builds on Ko-fi)                              | own license file                   | BSD-3-Clause          | MIT                                     | GPL-2.0             | MIT-0                 |
| Automated tests  | About 300 (Rust, unit, UI) on 3 systems            | -                                  | Yes                   | -                                       | Yes                 | -                     |

## Getting posts

| Feature                                                  | This app                                                             | whyamihere773  | KToolBox        | Yuvi9587       | gallery-dl | kumono |
| -------------------------------------------------------- | -------------------------------------------------------------------- | -------------- | --------------- | -------------- | ---------- | ------ |
| Single posts, creators, site search                      | Yes                                                                  | Yes            | Yes             | Yes            | Yes        | Yes    |
| Paste, drop or import many links                         | Yes                                                                  | Yes            | Yes             | Yes            | Yes        | Yes    |
| Search creators by name                                  | Yes                                                                  | -              | Yes             | -              | -          | -      |
| Browse a post's files with thumbnails before downloading | Yes                                                                  | Partly         | Partly (web UI) | -              | -          | -      |
| Image viewer while picking files                         | Yes                                                                  | Yes            | -               | -              | -          | -      |
| Linked accounts of a creator                             | Shown                                                                | -              | -               | -              | -          | Yes    |
| Preview-only files (signed relay links)                  | Yes                                                                  | -              | -               | -              | -          | -      |
| Comments                                                 | Yes                                                                  | -              | -               | -              | Yes        | -      |
| Announcements                                            | Yes                                                                  | -              | -               | -              | Yes        | -      |
| Outside links (Mega, Drive...) and passwords             | Saved, listed, downloaded                                            | Downloads them | -               | Downloads them | Metadata   | -      |
| Downloads from outside hosts                             | Yes: Mega (decrypted), Drive, Dropbox, Pixeldrain, GoFile, MediaFire | Yes            | -               | Yes            | Some       | -      |

## Choosing what to download

| Feature                                         | This app               | whyamihere773          | KToolBox          | Yuvi9587 | gallery-dl        | kumono |
| ----------------------------------------------- | ---------------------- | ---------------------- | ----------------- | -------- | ----------------- | ------ |
| File types by category                          | Yes                    | Yes                    | Yes               | Yes      | Yes               | Yes    |
| Exact extensions to keep or skip                | Yes                    | Partly                 | Yes               | Partly   | Yes               | Yes    |
| Keywords a post must have                       | Yes                    | Yes                    | Yes (title)       | Yes      | Yes (expressions) | -      |
| Words that skip a post or a file                | Yes                    | -                      | Yes               | Yes      | Yes               | -      |
| Regular expressions in filters                  | Yes                    | -                      | Yes               | -        | Yes               | -      |
| Date range                                      | Yes                    | Partly                 | Yes               | -        | Yes               | -      |
| Newest N posts                                  | Yes                    | -                      | Offset and length | -        | Ranges            | -      |
| Skip files already downloaded (by content hash) | Yes                    | Partly                 | Partly            | Yes      | Archive file      | Yes    |
| Remove words from names                         | Yes                    | -                      | -                 | -        | Partly            | -      |
| Name templates                                  | Yes, with live preview | Yes, with live preview | Yes               | -        | Yes               | -      |

## Downloading

| Feature                                              | This app | whyamihere773      | KToolBox   | Yuvi9587 | gallery-dl     | kumono         |
| ---------------------------------------------------- | -------- | ------------------ | ---------- | -------- | -------------- | -------------- |
| Resume after pause, network loss or restart          | Yes      | Yes                | Partly     | Yes      | Yes            | Yes            |
| SHA-256 check of every file                          | Yes      | -                  | -          | -        | -              | Yes            |
| One ZIP per post (ZIP64, split parts)                | Yes      | -                  | -          | -        | Post-processor | -              |
| Polite limits and 429 cooldowns                      | Yes      | Yes                | Yes        | -        | Yes            | Partly         |
| Proxy and Tor                                        | Yes      | Partly             | Yes        | -        | Yes            | Partly (proxy) |
| Speed limit                                          | Yes      | -                  | -          | -        | Yes            | -              |
| Waits for the network instead of failing             | Yes      | -                  | -          | -        | -              | -              |
| Waits instead of failing when the disk is full       | Yes      | Yes                | -          | -        | -              | -              |
| Download window (for example at night)               | Yes      | Yes                | Cron plans | -        | -              | -              |
| Keeps the computer awake                             | Yes      | Yes                | -          | -        | -              | -              |
| Quit, sleep or shut down when done                   | Yes      | -                  | -          | -        | -              | -              |
| Queue with pause, reorder and retry per file         | Yes      | Partly             | Yes        | -        | -              | -              |
| Retry all failed, export failed list                 | Yes      | Yes                | Rerun      | -        | -              | -              |
| Notices dead media servers, falls back to thumbnails | **Yes**  | -                  | -          | -        | -              | -              |
| Unpacks ZIP archives with the post's passwords       | Yes      | Yes (zip, rar, 7z) | -          | -        | -              | -              |
| Retries failed files later by itself                 | Yes      | Yes                | -          | -        | -              | -              |

## Keeping up and looking back

| Feature                                                  | This app           | whyamihere773     | KToolBox   | Yuvi9587 | gallery-dl        | kumono |
| -------------------------------------------------------- | ------------------ | ----------------- | ---------- | -------- | ----------------- | ------ |
| Watchlist with new-post badges and notifications         | Yes                | Yes               | Sync plans | -        | -                 | -      |
| Download new posts automatically                         | Yes                | Yes               | Yes        | -        | -                 | -      |
| Per-creator folder, mode and filters                     | Yes                | Yes               | Per plan   | -        | -                 | -      |
| Favorites with notes                                     | Yes                | Partly            | Yes        | -        | Account favorites | -      |
| History with download again and CSV                      | Yes                | Partly            | Yes        | -        | -                 | -      |
| Statistics                                               | Yes                | Yes               | Overview   | -        | -                 | -      |
| Offline gallery of everything downloaded                 | Yes                | Yes               | -          | -        | -                 | -      |
| Find deleted or moved files and get them back            | Yes, by themselves | Yes               | -          | -        | -                 | -      |
| Sort files you already have, also from other downloaders | **Yes**            | -                 | -          | -        | -                 | -      |
| Crash-safe queue                                         | Yes                | Yes               | Yes        | -        | -                 | -      |
| Read markers on posts                                    | **Yes**            | -                 | -          | -        | -                 | -      |
| Portable mode, full backup and restore                   | **Yes**            | Partly (portable) | -          | -        | -                 | -      |
| Browser extension hands downloads to the app             | **Yes**            | -                 | -          | -        | -                 | -      |

## The app itself

| Feature                                  | This app                          | whyamihere773 | KToolBox  | Yuvi9587 | gallery-dl | kumono   |
| ---------------------------------------- | --------------------------------- | ------------- | --------- | -------- | ---------- | -------- |
| Native app for Windows, macOS and Linux  | Yes                               | Python        | Python    | Python   | Python     | Rust CLI |
| Tray, start at sign-in, taskbar progress | Yes                               | -             | -         | -        | -          | -        |
| Languages                                | 9                                 | 14            | Docs in 7 | -        | English    | English  |
| Themes                                   | 6, accents and 6 hand-drawn looks | -             | -         | -        | n/a        | n/a      |
| Searchable help inside the app           | Yes                               | Yes           | Docs site | -        | Docs site  | -        |

## Left out on purpose

- **RAR and 7z archives, converting images, tagging audio, AI character
  recognition.** These change your files or need large extra components;
  dedicated tools do them better. ZIP archives are unpacked.
- **Hosts that need an account or a captcha** (Bunkr and similar). Their
  links are still listed and saved to `links.txt`.
- **Signing in.** Everything the app does works without an account, and no
  password or cookie ever has to be handed to it.
- **Discord servers on Kemono.** They are a chat archive rather than posts;
  they may come later.
