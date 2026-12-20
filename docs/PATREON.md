# Patreon import (experimental)

The Patreon provider is a native Rust adapter. It does not launch `patreon-dl` as a separate process: imported posts are converted into Pawchive's existing post model and enter the same persistent download queue, file planner, ZIP/individual modes, retry/resume engine, progress reporting and history.

## Set up a session

1. Sign in to Patreon in your browser.
2. Open the browser's developer tools, select **Network**, and reload a Patreon creator or post page.
3. Select a request to `www.patreon.com` and copy the value of its **Cookie** request header. Treat it like a password.
4. In Pawchive Downloader, open **Settings → Network → Patreon session**, paste the Cookie header, and save it.
5. Paste a supported Patreon creator, post or collection URL into Browse or the batch queue.

The app accepts either the cookie value or a complete `Cookie:` header. The cookie is held in memory only; it is not written to Settings, the Library database, logs, or download metadata. It is cleared when the app exits, so it must be entered again after a restart. Use **Clear session** to remove it before closing the app.

## What it imports

- Creator feeds such as `https://www.patreon.com/creator/posts`.
- Individual post links such as `https://www.patreon.com/posts/post-title-123456`.
- Collection links such as `https://www.patreon.com/collection/123456`.

The provider imports media exposed by Patreon as direct downloadable URLs, including supported images, audio and attachments. HLS/DASH playlist URLs (`.m3u8` / `.mpd`) are not treated as downloadable files by this adapter.

A post is accepted only when Patreon explicitly reports that the signed-in account can view it. This is not an access bypass: locked posts, missing access flags, inaccessible campaigns and unavailable media are not forced open. The integration does not attempt to defeat DRM, membership checks or other access controls.

## Network and privacy

Patreon page and API requests use Pawchive's configured HTTP client (including the selected proxy) and shared site rate limiter. The session cookie is sent only to HTTPS requests on Patreon's own host. It is not sent to media CDN hosts; file transfers use the normal Pawchive downloader and its existing public-URL checks.

The cookie grants access to the signed-in account. Do not paste it into issues, logs, screenshots, chat, or source control. If it is exposed, sign out of other sessions or revoke the session through Patreon.

## Current limits

This is an experimental first integration. Creator, post and collection imports are supported; Patreon Shop products, comments, livestream/DRM content, and adaptive HLS/DASH streams are not currently imported. Patreon can change its private web JSON:API at any time, so a provider update may be needed if its page bootstrap, relationship names or response fields change.
