# Changelog

All notable changes to Pawchive Downloader. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project uses
[Semantic Versioning](https://semver.org/).

## [Unreleased]

### Added

- A website at https://voxdroid.github.io/PawchiveDownloader/ in all nine
  languages: the live demo, a short narrated film, a full comparison page, a
  build-and-develop guide, site search and a switcher for every look. Its
  source is in `site/`.

### Changed

- docs/COMPARISON.md checked again on 11 December 2026 against each
  project's own pages. Several tools changed since November: whyamihere773's
  app now has an offline gallery and retries failed files by itself, and
  turned Kemono and Coomer off for now; Yuvi9587's app downloads from outside
  hosts; gallery-dl moved to Codeberg. Cells the projects' current
  documentation no longer backs are now "-", and star counts are gone.
- Updated components: Svelte 5.60.2, Vite 8.4.1, serde_json 1.0.156 and
  others.

### Security

- **The browser bridge checks every address it is sent**: links found in a
  post's text, file addresses and thumbnail addresses are all checked before
  anything is fetched. Before, only links sent without any post text were
  checked, so a paired caller could point the app at a computer on your own
  network. (#57, #58)
- **More local addresses are refused**: the check now also refuses
  0.0.0.0/8, carrier-grade NAT, multicast, reserved, benchmarking and
  documentation ranges; IPv6 addresses that carry an IPv4 one (compatible,
  NAT64, 6to4, Teredo), site-local and multicast IPv6; and local names (a
  single word, `localhost.` with a trailing dot, `.local`, `.internal`,
  `.lan`, `.home.arpa`). 23 such forms got through before. A name that only
  turns out to be local when it is looked up is not caught yet. (#58)
- **No redirects from the internet to your network**: a download no longer
  follows a redirect from a public server to a local address. Redirects
  within a local network still work, and the limit of 8 redirects is the
  same. (#58)
- **Direct links are web links only**: a direct download must be `http` or
  `https` and is never fetched from this computer or a private or link-local
  address. (#57)
- **Download folders are checked wherever they come from**: a folder set for
  a single download, or kept with a watched creator in an imported backup,
  has to be a usable folder just like the one in Settings, and a folder path
  longer than 1024 characters is not accepted. (#57)
- The bridge checks the site and creator id of a creator it is asked to
  watch. (#57)

### Fixed

- **Big pictures in the Library**: pictures and short videos are shown whole
  up to 1 GB; a bigger file is refused, since no window could show it and it
  may not be what its name says. Big files are read two at a time, and when
  the computer runs out of memory the picture fails to load instead of the
  app closing. Videos over 16 MB are still played in 4 MB parts. (#57, #58)
- **Thumbnails**: a picture built to take up huge amounts of memory once
  opened (a decompression bomb) no longer gets a thumbnail, while very long
  comic strips still do; the limit is the memory a picture needs, not its
  size in pixels. (#57, #58)
- The Library's player no longer gets an error when it asks for a part of a
  video in a form the app can't read; the whole file is sent instead, and a
  part past the end is still refused. The bytes sent always match what the
  app says it is sending. (#58)
- On Android, videos scrolled out of sight in the Library let go of their
  thumbnails, so long scrolls no longer run the phone's web view out of
  memory. (#57)
- The same post downloaded twice with different links is no longer taken for
  a duplicate and skipped. (#57)
- A watchlist check that was cancelled or only covered some creators no
  longer counts as the last full check, so the next one isn't skipped.
  (#57)
- A folder name cut short to fit no longer ends in a dot, which Windows
  can't use; folders nested very deep are shortened so the whole path stays
  under 240 characters; and backslashes and a trailing slash in the ZIP
  archive name pattern are read as folders, the same way in the app and in
  the downloader. (#57, #58)
- The comments and links files saved next to a ZIP archive, and a creator's
  announcements file, get safe file names like everything else. (#57)
- A post title or link with quotes no longer breaks the post page saved with
  a download. (#57)
- A Mega folder link whose key has special characters opens. (#57)
- Links in post text lose trailing `:`, `!`, `?` and `>` as well as the
  punctuation trimmed before, so a link at the end of a sentence works.
  (#57)
- A post's Download button shows for every link the downloader can fetch,
  including `db.tt`, Google Drive download links and direct links to files,
  and never for links that aren't `http` or `https`. (#57)
- Linked accounts loaded for one creator can no longer show up on the next
  creator's page when you switch quickly. (#57)
- Organize downloaded files reads Windows paths written with backslashes.
  (#57)
- The update check still finds the newest version when GitHub's list of the
  last 30 releases has no stable one. (#57)
- Keyboard focus moves into the picture viewer when it opens, Tab stays
  inside an open dialog or the viewer, and focus goes back to the button
  that opened it on close. The creator picture button in a post has a name
  for screen readers. (#57)

## [2.3.0] - 2026-12-06

A Tools page sorts the files you already have into the folders and names set
in Settings, also files from KemonoDownloader and other downloaders, and six
hand-drawn looks redraw the whole app.

### Added

- A Tools page in the desktop app, with Organize downloaded files: it
  renames and moves files you already have to the folder and file names set
  in Settings, also files saved by older versions or by other downloaders
  such as KemonoDownloader. Files are recognised by their content, so their
  old names do not matter. The creators come from the app's records and
  from folder names, and more can be added by their link. Every move is
  shown before anything happens; files are never overwritten (a name
  already taken gets a number), extra copies and unknown files stay where
  they are, a post's own notes and texts go along with it when they sit in
  a folder of that post's own, and folders left empty are removed. A run
  can be undone, also in part when some files changed since, and files the
  app did not know before are known after it. Names holding the download
  day keep each file's own day. A run cut short (the app closed, a drive
  pulled) can still be undone, and leaves no half-copied files behind. New
  downloads wait while files are being moved, and the queue says why. A
  long list of files that could not be moved shows the first fifty; the
  logs hold all of them. (#44)
- The Missing files check is also reachable from the Tools page.
- Hand-drawn looks, an extra choice in Settings > Appearance > Look: Night
  ink, Sketchbook, Riso print, Blueprint, Neon and Sticker pack. Each one
  redraws every icon in its own style (wobbly ink, pencil with hatching,
  two offset print inks, drafting lines, glowing tubes, die-cut stickers),
  brings its own colors, paper or wall, panels, buttons and highlights,
  and puts a waving cat on empty pages. The icons are drawn by the app
  from the ones it already has, so the looks add little to the download.
  Standard stays the default and keeps the theme and accent color chosen.
  With Windows high contrast on, the app uses Standard until it is off.

### Changed

- Ctrl+8 opens Tools in the desktop app, so Logs moved to Ctrl+9; Settings
  stays on Ctrl+,. The sidebar's tips no longer name Ctrl+10 and up, which
  never did anything.
- Updated components: Tauri 2.13.0.

### Fixed

- One broken post in the site's answer (a missing id, a title or file of the
  wrong kind) no longer loses the whole page of fifty posts, a creator's
  scan, its comments, announcements or linked accounts, or the creator
  search list; only that entry is left out. A page with left-out posts no
  longer looks like the last page, so the rest of a creator still loads.
- A post the site lists twice, or the same post number under two creators,
  is downloaded once each instead of twice or not at all, and tags, linked
  accounts and new posts are shown once.
- Pages someone waits on (a creator, a post, a search) give up within
  seconds when the site is rate limiting or unreachable, instead of waiting
  up to many minutes. Every request now has a time limit, and an answer
  larger than 256 MB is refused.
- When the creator list cannot be refreshed, the old list is used without
  trying again on every search.
- Text with thousands of nested tags, and comments listed many times or
  replying to each other in a loop, no longer freeze a download; every
  comment is still saved once.
- A post id from the site can no longer point outside the download folder.
- The same download asked for twice at once (two clicks, the browser
  extension and the app together) is queued once.
- A file being retried keeps its name to itself, so another download cannot
  write into it meanwhile, and a file left at its name by something else is
  checked before it counts as done.
- A file from Google Drive or another outside host whose real name is
  already taken in the folder is numbered instead of replacing the other
  file.
- A watched creator's new posts are queued once, also when a check and a
  click on Download new happen together.
- Settings, favorites and the saved queue are no longer overwritten with an
  older copy when two changes happen at the same moment: a note edited while
  its favorite downloads is kept, and a removed favorite stays removed.
- Saved downloads or watched creators the app cannot read (for example from
  a newer version) are kept instead of deleted.
- File names with some unusual letters (such as the Kelvin sign) no longer
  close the app, and Windows device names written with superscript digits
  (`COM¹`) are renamed like the others.
- Notifications and job titles say "Posts: 1" instead of "1 posts", in
  every language.
- Pages that could not load (Downloads, History, Watchlist, Stats) say so,
  with Retry, instead of loading forever.
- The browser extension's connection in Settings says it could not start
  (its ports taken) instead of "Starting" forever.
- Errors that went unseen now show: exporting or editing favorites,
  exporting failed files, clearing finished downloads, queueing a watched
  creator's new posts, and links of a batch that could not be queued.
  Clearing the history no longer shows an error and a success together.
- A watchlist check that could not reach some creators says so instead of
  "nothing new"; adding, importing and Download new ignore repeated clicks.
- Importing settings applies what the app accepted, so a file with an
  unknown language or missing values no longer breaks the page.
- In Recent posts, two posts from different sites with the same number are
  both shown and selected separately, and a doubled entry from the site no
  longer stops a list from drawing.
- On narrow phones the creator page, a post's long filter labels (German,
  for example), the watchlist and the stats fit the screen.
- Finishing the first setup on Android no longer raises an error in the
  background.

## [2.2.0] - 2026-12-04

The app now runs on Android phones and tablets, from the same code as the
desktop app, and a fresh install starts with a short setup.

### Added

- **Android** (8.0 and newer): the whole app, with the same download engine.
  - Phones get a bar at the bottom with Browse, Downloads, Library and
    Watchlist, and More for the other pages; tablets keep the sidebar.
    Every page fits a phone's width, and the download bar stays at the
    bottom, just above that bar. A creator's filters fold behind one
    Filters button, with the number in use, so the posts start higher, and
    the Ko-fi card in Downloads sits under the downloads.
  - Held sideways, a phone gets the download options behind one button and
    a lower creator banner, so the posts keep most of the screen.
  - Downloads keep going in the background, with their progress in a
    notification and a notification when they finish. Back on the first page
    leaves the app running; swiped away from the recent apps, it stops, and
    the queue resumes when it is opened again.
  - Share a link to the app from any app, even inside a longer text, or open
    Pawchive, Kemono and Coomer links with it.
  - Downloads go to `Download/Pawchive`, where gallery and file apps see
    them. Downloaded files and folders open in other apps (Show in folder
    opens the system's Files app at the file's folder, also on phones whose
    own file manager is another one), and settings, backups, history and
    favorites export and import through Android's file dialogs.
  - The status and navigation bars follow the theme, also after the
    system's text or display size changed while the app was open.
  - Large system text sizes are followed, also when changed while the app is
    open: the labels of the bottom bar and of filter buttons shrink to fit
    (or take a second line) instead of being cut off, and the search, filters
    and buttons of History, Downloads, Favorites and Statistics take lines of
    their own. With very large text, Browse takes its layout for narrow
    phones.
  - On phones a post's title takes the whole width under the creator, the
    date and the buttons; the trail of pages in Browse keeps the last two,
    with … for the ones before; the arrows of the image viewers sit under
    the picture, which gets the whole width; and the download totals show
    two by two.
  - Back closes an open dialog or image viewer, as it does the More sheet,
    instead of leaving the page under it.
  - The bottom bar steps aside while the keyboard is up, so the page keeps
    more of the screen.
  - The image viewers take a pinch to zoom, a double tap for the actual size
    and a swipe for the next or previous file, and leave out the list of
    keyboard keys.
  - It behaves as an app, not a web page: two fingers zoom only the pictures
    in the viewers, never the whole app; a tap no longer flashes a box; and a
    tapped button no longer stays lit, but shows its hover look while it is
    pressed.
  - On Android 12 and later the splash screen fades straight into the app,
    without an empty screen and a loading page in between.
  - Text that speaks of the tray, the window or the keyboard has an Android
    wording in all nine languages.
  - When Android System WebView (or Chrome, which takes its place on some
    phones) is too old for the app's pages, older than version 111, the app
    says so at start, with a button to update it from the Play Store.
  - Official builds include a signed APK for 64-bit and 32-bit ARM phones
    and tablets, on Ko-fi next to the desktop installers.
  - Not on Android: the tray, start at sign-in, the browser extension,
    watching copied links, sleep or shut down when done, a folder chosen per
    download, full screen and keyboard shortcuts.
- **A first-run setup**: a fresh install asks for the language, then for the
  download folder, or on Android for what the system has to allow (access to
  files, notifications, opening site links), each with its state and a button
  to allow it. Updates from earlier versions never see it.

### Fixed

- Rows no longer show through above the bar of Settings sections when it is
  pinned at the top.
- Rows scrolling under the address bar of Browse no longer show in its
  rounded corners.
- Counts no longer read "1 posts", "1 pages" or "1 watched creators" in the
  remembered files, missing files, creator scan and restored backup messages.
- Addresses such as `javascript:`, `file://` or `ftp://` in Browse are
  refused instead of being searched as a creator's name or read as a site
  page.
- Without a connection, the Browse pages say within seconds that the server
  could not be reached, instead of showing Loading for up to an hour.
  Downloads still wait for the connection to come back.
- A post, creator or search that answered late no longer replaces the page
  opened after it.
- The search field of Recent posts no longer runs off narrow screens, and
  the address bar shows the site and the search the list shows.
- Long lists of posts no longer stutter in a fast scroll, most of all on
  phones.
- A download cut off by closing the app continues into its unfinished file
  when the queue resumes, instead of starting again under a new name such as
  `name (1).jpg` and leaving the unfinished file behind.
- **A proxy that cannot be used no longer lets the app connect directly**:
  when the proxy address in Settings was not valid, the app went on without
  it and connected straight to the sites. It now connects to nothing and says
  why until the proxy is fixed or turned off.
- The welcome screen fits small windows: the languages are three to a row
  and the page sits in the middle, so the button is never pushed out of view.

- Settings and favorites files bigger than 8 MB are refused with a message,
  as backups already were, instead of being read whole into memory.
- The browser extension can only add a real creator to the watchlist: empty
  or overlong names and ids are refused, and the bridge accepts only a
  numeric port after `127.0.0.1` or `localhost`.

- **A damaged library no longer stops the app from opening**: when its
  database file could not be read, the app closed at once without a word. It
  is now kept aside, renamed with the time, a new library is started, and the
  app says so with a button to show the old file.
- Settings whose control would squeeze their text (on a tablet, or in a
  narrow window) put the control under the text.
- Opening a file that is not text (in the batch queue or favorites import)
  says so in words instead of showing a system message.
- A download folder picked in Settings or the setup screen is checked at
  once, so a folder that cannot be written to (such as Program Files) is
  refused with a message instead of failing at the first download. A backup
  or settings file whose download folder cannot be used on this device keeps
  the folder in use.
- The free-space and schedule banner above Browse is no longer partly hidden
  under the address bar.
- The image viewers stay within the window when a file's name is longer
  than the window is wide (common on Coomer), instead of the picture running
  off its edge.
- Actual size in the image viewers (the 1:1 button, the 1 key and a double
  click) shows one image pixel per screen pixel on high-resolution displays
  too, as its tip says, instead of zooming in further.

## [2.1.2] - 2026-12-01

Mega folders download real, working files under their real names and every
Mega file is checked (issue #27), "sleep or shut down when done" waits for
downloads queued in the meantime, and archives from Japanese Windows unpack
with their real names.

### Changed

- **The update check only announces published releases**, so it never
  points to a version that cannot be had yet.
- Updated components: Tauri 2.12.7, Svelte 5.59.2, Vite 8.4.0 and others.

### Fixed

- **Mega folders download real, working files**
  ([#27](https://github.com/VoxDroid/PawchiveDownloader/issues/27)): a Mega
  folder shared inside other shared folders gives each file one key per
  share, and the app took the first instead of the one the link opens. Its
  files were saved under their Mega handle (`CxclUJwQ`), without an
  extension and still encrypted. The key is now the one the file's name
  decrypts with, so it can never be taken by mistake.
- **Every Mega file is checked**: the decrypted file is compared with the
  check Mega keeps in its key (its MAC), so a damaged download is fetched
  again instead of being kept, and a link whose key does not open its files
  stops with that reason instead of saving noise.
- **A Mega file cut short while decrypting is not damaged**: files were
  decrypted in place, so a decryption interrupted by closing the app was
  done a second time over the half that was already decrypted. They are now
  decrypted into a new file, and the download stays as it was until that
  file is complete and checked.
- **Mega links with the key written after them work**: posts often give the
  key apart (`mega.nz/file/ID #KEY`, or "Key: KEY" next to the link). It is
  now joined to the link, also for posts the browser extension sends.
- **Several links of one host in a post get a folder each** (`Links/Mega/1`,
  `Links/Mega/2`): two shares with a file of the same name wrote into one
  file, at the same time when they downloaded side by side.
- **Two files of one shared folder with the same name are both kept**: the
  second is numbered instead of replacing the first.
- **Dropbox folders are named after the folder** (`Process Videos.zip`)
  instead of the id their link ends in.
- **Mega's transfer limit says so**: when Mega's free transfer quota is used
  up the download says it goes on when the quota resets, instead of
  "HTTP 509".
- The log names each outside link's files and host, so a report shows what
  was downloaded from where.
- **Sleep or shut down after the downloads waits for new ones**: downloads
  queued during the minute before the computer slept or shut down (by hand,
  by the watchlist or from the browser) were cut off by it. The countdown now
  waits for them and starts again when they are done, with the action still
  chosen.
- **Japanese file names in archives**: ZIP archives made on Japanese Windows
  store names in Shift-JIS without saying so, and they were unpacked under
  garbled names (`âCâëâXâg`). They now keep their real names.
- **Archives with names Windows cannot hold unpack**: a name such as `a:b`
  or `CON` made the whole archive fail; such names are now cleaned like any
  other file name.
- **The size limit of unpacking counts real bytes**: it trusted the sizes an
  archive declares, which a crafted archive can understate to fill the disk.
- **MediaFire files keep their names**: they were saved with `+` for every
  space (`C.+Valley+1.1.zip`); the name MediaFire gives with the file is now
  used, as for Dropbox folders.

## [2.1.1] - 2026-11-25

Security and reliability fixes from a full audit: the browser bridge can no
longer be paired by guessing or write outside your download folder, a failed
first watchlist check no longer floods you with "new" posts, and the Library
viewer, imports, favorites and watchlist cards behave as they should.

### Security

- **Pairing codes cannot be guessed**: five wrong codes withdraw the code on
  show. Before, another extension or a program on the computer could try all
  million six-digit codes in the two minutes a code lasts.
- **The browser bridge cannot choose the download folder**: a folder sent
  with a download from the browser is ignored, and files go to the folder in
  Settings. A paired caller could otherwise write files into any folder,
  such as Startup.
- **Only web and mail links open**: links in posts are opened only when they
  are `http`, `https` or `mailto`, never a file or another program's scheme.

### Fixed

- **A failed first watchlist check no longer floods you with "new" posts**:
  when the first check of a creator failed (offline, the site down), the next
  good one reported their whole first page as new, and with automatic
  download on, downloaded it all. It now takes the starting point instead.
- **A re-download that fails does not keep the old file**: after a failed
  try that removed its partial file, a file being downloaded again (or
  replaced by the Overwrite setting) could be marked done with the old copy
  still in place.
- **Downloading again keeps a paused download paused** and a creator scan
  scanning, instead of queueing it.
- **The Library viewer stays on its picture** when the list changes while it
  is open (a download finishing puts new posts first), and the Library reads
  again when a download finishes during a scan instead of missing it.
- **Long videos in the Library are read a piece at a time** whatever range
  the player asks for, instead of loading a whole multi-gigabyte file into
  memory.
- **Files saved by Windows Notepad import**: a byte order mark at the start of
  a settings, backup or favorites file no longer breaks the import or drops
  the first favorite.
- **Importing a file that is not settings says so** instead of reporting
  "Settings imported" while nothing changed; a setting that cannot be saved
  no longer stays on screen as if it were.
- **Favorites are added once**: a link pasted twice, or one already in your
  favorites, is no longer counted as added (and no longer looked up on the
  site); "Those are in your favorites already" says so.
- **Importing a watchlist skips creators you already follow** instead of
  looking each of them up on the site again, and the Watchlist page reads its
  list once when it opens.
- **A post with nothing to save says so**: no file picked and "Save post
  text" unticked no longer queues an empty download.
- **Browse follows your default options**: a page opened before you changed
  the download mode, text, skip or filter defaults in Settings now uses the
  new ones.
- **The same message shows once**: pasting the same wrong link twice no
  longer stacks copies of the same notice.
- **The download schedule closes on daylight saving night**: an opening time
  in the hour the clocks skip no longer leaves downloads running all night.
- **On Linux, folders that differ only in case are both in the Library**.
- **"Last seen" for paired browsers is written at most every 30 seconds**,
  not on every call, and a browser removed in Settings cannot come back
  through a call that was running at the same time.
- **Watchlist cards stay inside their border**: a creator with new posts no
  longer pushes the "new" badge and the download button past the edge of the
  card, and post dates show in full next to titles that are shortened.
- **Creator pictures that cannot load show initials**: in Browse, creator
  search, the watchlist, favorites and the Library, a picture that is
  missing or cannot load (offline, removed, a site that is down) shows the
  creator's initials on a color made from their name instead of a
  broken-image symbol. The initials also show while the picture loads.
- **Blur previews covers the Library**: with the setting on, Library tiles,
  video tiles and the Library viewer stay blurred until pointed at, as
  thumbnails in Browse already did, and so does video in the Browse viewer.
- **Search fields show focus around the whole field**: the settings, help
  and other search boxes with a clear button drew the focus ring around the
  text only, cutting the button off; the filter terms field had a second
  ring inside its own.

## [2.1.0] - 2026-11-24

The Library: an offline gallery of everything in your download folders,
with zoom, full screen and video playback. Also previews that load again,
Back and forward in Browse, files deleted from disk downloaded again, a
redesigned pairing with the browser extension and evenly centered icons.

### Added

- **The Library shows everything in your download folders**: not only the
  files the app recorded, but also images and videos it has no record of,
  saved by another install (the portable and the installed app, another
  computer), by the browser extension, or before the history was cleared.
  They are placed by the folder names the app writes
  (`Site/Creator (service)/date Title [post id]/`, also with files of
  unpacked archives and outside links below a post), joined to the post and
  creator the app knows, and grouped by folder when the layout is different.
  The download folder and the folders of past downloads are scanned when the
  Library opens (no network, a second or so for thousands of files). The
  window still never names a path: found files get an id from their path,
  size and time, and only files found by the scan are served.
- **Library: an offline gallery of your downloads**: a new page shows the
  images and videos the app downloaded, by creator and post, straight from
  your disk with no site and no network. Search creators and posts, show
  only images or videos, sort, and pick the tile size; video tiles play muted
  when you point at them. Thumbnails are made once (480 px, cached in the
  app's data folder). Files deleted or moved since are left out and counted.
  The window reads the files through a private `pdl-media` protocol that only
  serves files the library recorded, by content hash and never by path, and
  only images and videos, with byte ranges so long videos start at once and
  seek instantly.
- **Library viewer**: arrow keys, a slideshow (Space), a strip of the post's
  files, videos with seeking, and buttons for Open in Browse, Show in folder
  and Open with the default app.
- **Video previews in Browse**: video tiles get a play button and the viewer
  plays them straight from the site's media server; when the server is down
  it says so instead of waiting forever.
- **Zoom and full screen in both viewers**: pictures fit the window and can
  be zoomed with the mouse wheel (toward the pointer), + and -, or the bar
  at the bottom (Fit, actual size 1:1), moved by dragging, and switched with
  a double click. Full screen with the button or F; closing the viewer
  leaves full screen.
- **Back and forward in Browse**: a creator, then a post, then Back returns
  to the creator list exactly as it was, at the same spot, without loading it
  again. A trail under the link bar shows where you came from (creator names
  and post titles) and jumps back to any step; Alt+Left and Alt+Right and the
  mouse's back and forward buttons work too. Up to eight pages stay loaded.
- **Download again**: a download whose files were all there already says so
  ("Nothing new: all 6 files are already in your download folder") and offers
  to fetch them again, replacing them instead of adding numbered copies.
  Job cards count "already downloaded" files apart from other skipped ones.
- **Image viewer previews first**: the viewer shows the thumbnail at once and
  swaps in the full image when it arrives. When a media server is down (as
  Kemono's and Coomer's often are) the preview stays, with a note saying so,
  instead of an endless spinner and then an error.

### Changed

- **A much faster Library**: thumbnails are made 15 to 60 times faster in
  development builds and about a third faster in release builds (the image
  decoders now always run fully optimized; a 3000 px PNG takes about 0.1 s),
  more of them at once on processors with more cores, and all of them ahead
  in the background when the Library opens, so scrolling finds them ready.
  The viewer shows the cached thumbnail at once and the full image as soon
  as it is decoded, and decodes the images on both sides ahead, so moving on
  is instant. Full files are cached by the window (their address is their
  content hash).
- **Icons sit in the middle of their badges**: the icons were drawn as Nerd
  Font text, whose glyphs are wider than their monospace cell, placed
  differently each and snapped to pixel rows, so the icons in empty pages,
  help topics, settings sections and other badges looked unevenly placed
  (up to 2 px across and 1.5 px down). They are now drawn as SVG from the
  same font's outlines, each centered on its own shape, with the same look
  and size; every badge is centered to within half a pixel
  (`scripts/icon-paths.py`).
- **Creator pages show the whole banner**: the name and the service, id and
  date line moved below the banner instead of covering it; only the avatar
  overlaps its edge, and the banner is a little taller.
- **Browse keeps its place**: going to Downloads, Settings or any other page
  and back to Browse shows the same post or creator, scrolled where you left
  it, instead of starting over.
- **Pairing with the browser extension, redesigned**: Settings > Browser
  extension now says plainly whether a browser is connected ("Connected to
  Microsoft Edge", with a green light) and lists each paired browser by name
  with Connected or when it was last seen. Pairing is three numbered steps
  with a large code, a copy button and a countdown, and the page notices the
  new browser by itself and confirms it. Codes can be cancelled or renewed.
  Unpairing in the extension removes the browser here too.
- **Existing files are skipped by default**: "If a file already exists" now
  defaults to Skip instead of Keep both, so downloading a post again no longer
  fills folders with `name (1).png` copies. Settings still on the old default
  move over once; a choice you made yourself is kept. Skip never drops a
  different file that only shares a name with another in the same download:
  that one still gets a number.
- The settings search box has room below it, so results no longer sit right
  against it.

### Fixed

- **Files already in the folder were missing from the Library**: when a
  download found a file already there that the app had no record of (after
  clearing the history, say), it was skipped as already downloaded but not
  recorded, so the Library stayed empty. The app now compares that file with
  the post's: the same file is recorded and shows in the Library, a
  different one that only shares the name is skipped and left alone. The
  Library also reads the library again by itself when a download finishes,
  instead of only on opening or Refresh.
- Large images and videos in the viewer were cut off instead of fitting the
  window.
- **Previews did not show**: the window's content security policy only let in
  images from `img.pawchive.pw`, so full-size images in the viewer
  (`n1.pawchive.pw` and the other media servers) and every Kemono and Coomer
  thumbnail, icon and banner were blocked. All three sites' hosts are allowed
  now, and a test keeps every supported site in the policy.
- **Deleted files were never downloaded again**: the library remembered every
  file it had saved and skipped it forever, even after it was deleted from the
  folder (the job then said "0 of 999 done" and the only way out was clearing
  the history). Now a file counts as downloaded only while it is still where
  it was saved; deleted or moved files are fetched again by themselves. The
  library keeps its records, so a download drive that is only unplugged does
  not lose them.
- A tooltip could break the page for a moment when the element under it was
  removed (Svelte "state_unsafe_mutation").

### Security

- **Safer ZIP unpacking**: the ZIP library is updated from 2.6.1 to 9.7.3,
  which fixes three problems a crafted archive in a post could exploit while
  being unpacked: headers that disagree could bypass checks and overwrite
  files (critical), symlinks with endless targets could crash the app or use up
  its memory (high), and a truncated encrypted entry could skip its
  authentication check (medium). Building from source now needs Rust 1.88 or
  newer.
- **Safer post text**: HTML entities in post text, file names and Google
  Drive folders are decoded in one pass, so text that shows `&amp;lt;` is no
  longer turned into `<`, and tags are removed until none is left, so pieces
  like `<<b>script>` cannot form a new one. An entity with an impossible
  number (such as `&#99999999;`) no longer breaks the post view.

## [2.0.0] - 2026-11-19

The first public release, and the successor to
[KemonoDownloader](https://github.com/VoxDroid/KemonoDownloader): Pawchive,
Kemono and Coomer in one app, outside hosts and a lot of convenience. Versions
1.0.0 to 1.1.1 were private test builds; the changes since then are below.

### Added

- **Kemono and Coomer** next to Pawchive: links (old kemono.su and
  coomer.su ones too), creator search, recent posts, the watchlist and every
  download work on all three. A new `{site}` name token; the default folder
  template is now `{site}/{creator} ({service})/...` (the old default moves
  over by itself).
- **Outside hosts**: files posts share on Mega (files and folders,
  decrypted on this computer), Google Drive (files and folders), Dropbox,
  Pixeldrain, GoFile, MediaFire and direct links are downloaded with the
  post, or one link at a time from a post's Links tab.
- **Unpacking**: downloaded ZIP archives can be unpacked next to
  themselves, trying the passwords the post mentions.
- **Dead media servers**: before a Kemono or Coomer download starts, one
  tiny request checks the site's media server; when it does not answer, a
  dialog offers to cancel, download thumbnails instead, or queue the full
  files to retry later. During downloads such a server is noticed within
  seconds instead of waiting for the network, and skipped for a while.
- **Automatic retries** of failed files after a chosen time, up to three
  times.
- **Browser bridge**: a paired browser extension (coming soon) can hand
  downloads to the app (loopback only, off by default).
- **Portable mode**: with a `data` folder next to the program everything
  stays there; the portable zip ships with one.
- **Backup and restore** of settings, watchlist, favorites and history.
- **Read markers** for posts opened before.
- **Copied links**: optionally, links copied anywhere are offered for
  opening.
- **Privacy**: blur previews until pointed at, and notifications without
  titles or names.
- **Compact sidebar** (Ctrl+B) and tooltips that are never cut off.
- **Open in Browse** on every download, history entry, favorite and
  watched creator, to see where it came from again.
- **Settings search** (Ctrl+F).
- Help topics for all of the above.

### Fixed

- Recent posts never finished loading: the list restarted itself after
  every page and kept sending requests.
- The link bar's focus ring was cut off at the top of the window.

## [1.1.1] - 2026-11-18

### Fixed

- The link bar on the Browse page stuck flush against the top of the
  window while scrolling, which cut off its focus ring. It now floats a
  little below the edge, and what scrolls behind it fades out.

## [1.1.0] - 2026-11-18

### Added

- Creator search: type a name in the link bar to search every creator on
  Pawchive (fetched at most once a day), filtered by service and sorted by
  match, favorites, update date or name. Creator pages show linked accounts.
- Filters: only posts with chosen words, skip posts or files with others
  (title and tags, or also the text; plain words or `/regex/`), the newest
  N posts, and file types to keep or skip. Defaults in Settings > Filters,
  changeable per download with the new Filters button.
- Remove words such as `[HD]` from titles and file names.
- Links to Mega, Google Drive, Dropbox and other file hosts, and archive
  passwords, are listed on a post's new Links tab and saved to `links.txt`.
- Save comments (with nested replies) and a creator's announcements.
- Download window: start downloads only between two times.
- Downloads wait when the drive is nearly full instead of failing.
- The computer is kept awake while downloads run.
- When done: quit, sleep or shut down after the queue finishes, after a
  cancellable 60 second countdown.
- Retry all failed files at once and export the failed list.
- Statistics page with lifetime totals, monthly chart, top creators and
  files by kind, plus a check that finds deleted or moved files and
  downloads only those again.
- Per-creator watchlist options: folder, format and filters.
- Image viewer in the post view, with arrow keys and selection.
- Help topics for all of the above, and docs/COMPARISON.md.

### Fixed

- Typing in the link bar right after returning to Browse could be replaced
  by the previous link once its lookup finished.

## [1.0.2] - 2026-11-18

### Fixed

- On Linux and macOS, posts with long names in Japanese, Chinese or Korean
  failed with "File name too long": names were limited to 120 characters,
  but these systems allow 255 bytes and such characters take 3 bytes each.
  Names now stay within 200 bytes as well.

## [1.0.1] - 2026-11-18

### Fixed

- The app closed when a download that has to look up posts first was
  started: a whole creator, a selection from a creator or listing, a batch,
  "Download again" from history, favorites, new watchlist posts, and Pause
  all or Resume all from the tray. Background work now always runs on the
  app's own runtime, whatever thread starts it.
- Two transfers could write the same file at once when "Replace it" was
  chosen; a file name another running transfer is using is never reused.
- Files were matched case-sensitively when choosing names, so `A.png` and
  `a.png` could collide on Windows and macOS.
- A server answering with a web page (an error page, a login wall or a
  captive portal) could be saved as the file when no checksum was known.
- Byte ranges are always requested uncompressed, so resumed files cannot be
  corrupted by a compressing proxy.
- With a folder template that puts every post in one folder, each post's
  `content.txt` overwrote the previous one; text files now carry the post id
  in that case.
- Removing a running job kept its file names reserved until the app was
  restarted.
- A job removed, cancelled or cleared just before the app was closed hard
  could come back on the next start; queue changes are now saved at once.

### Changed

- A bug in a single download can no longer close the app: it fails that
  item with a short message instead. A crash report is written next to the
  log file, and the app points to it on the next start.
- Lost connections are waited out (for up to an hour) instead of using up
  the retries and failing the queue; the log says when the app is waiting.
- The download folder is checked before anything is queued, so a missing or
  read-only folder gives one clear message instead of a failure per file.
- Queuing the same download twice (a double click, the same batch again)
  points to the job already in the queue instead of downloading twice.
- A file another job has finished in the meantime is skipped when its turn
  comes, not downloaded again.
- One notification for a batch of downloads instead of one per job, sent
  without holding up the downloads.
- Large queues are saved incrementally: only jobs that changed are written,
  instead of the whole queue every few seconds.
- Progress shows while a creator is still being scanned, and archives show
  "Building archive" while they are written.
- Errors are explained in words (for example "Not on the server (HTTP 404)").
- Ctrl+V anywhere on the Browse page opens a pasted Pawchive link.
- Interface commands run off the window's thread, keeping the window smooth
  during database and file work.
- Opening paths from the interface is limited to folders, and the text
  import and export commands to text file types.

## [1.0.0] - 2026-11-18

The first version of the desktop app, a private test build.

### Added

- Browse: paste or drop links to posts, creators and searches; pick files with
  thumbnails, type filters, Shift-click ranges and "hide what I have"; load a
  creator's posts page by page with site search, date range and title filters.
- Downloads as separate files, one ZIP archive per post (ZIP64, optional
  parts), or thumbnails only.
- A Rust download engine: at most five transfers and one new request per
  second, shared site cooldowns on 429 and 503, retries with growing pauses,
  resumable `.part` files with HTTP Range, SHA-256 verification, duplicate
  skipping by content hash, relay links for preview-only files, thumbnail
  fallback, post text and metadata.
- Creator scans that start downloading while still scanning.
- Batch queue and URL import from text files; links passed on the command line
  or by a second launch open in the running app.
- Queue with pause, resume, cancel, retry, per-file retry and reordering,
  saved continuously so it survives crashes.
- History with CSV and JSON export, show in folder and download again.
- Watchlist with scheduled checks, notifications and automatic downloads.
- Favorites with notes, import and export.
- Tray icon, background running, taskbar progress, start at sign-in.
- Proxy support (system, none, custom HTTP/HTTPS/SOCKS5, Tor) and a speed limit.
- Update check that points to the official build on Ko-fi.
- Searchable help guide, live logs with a rotating log file.
- Nine languages, six themes plus Match system, accent colors, reduced motion,
  JetBrains Mono Nerd Font with icons from the font.
- Tests: Rust unit and integration tests against a mock Pawchive, Vitest unit
  and component tests, Playwright interface tests; CI on Windows, macOS and
  Linux.

[Unreleased]: https://github.com/VoxDroid/PawchiveDownloader/compare/v2.3.0...HEAD
[2.3.0]: https://github.com/VoxDroid/PawchiveDownloader/compare/v2.2.0...v2.3.0
[2.2.0]: https://github.com/VoxDroid/PawchiveDownloader/compare/v2.1.2...v2.2.0
[2.1.2]: https://github.com/VoxDroid/PawchiveDownloader/compare/v2.1.1...v2.1.2
[2.1.1]: https://github.com/VoxDroid/PawchiveDownloader/compare/v2.1.0...v2.1.1
[2.1.0]: https://github.com/VoxDroid/PawchiveDownloader/compare/v2.0.0...v2.1.0
[2.0.0]: https://github.com/VoxDroid/PawchiveDownloader/compare/v1.1.1...v2.0.0
[1.1.1]: https://github.com/VoxDroid/PawchiveDownloader/compare/v1.1.0...v1.1.1
[1.1.0]: https://github.com/VoxDroid/PawchiveDownloader/compare/v1.0.2...v1.1.0
[1.0.2]: https://github.com/VoxDroid/PawchiveDownloader/compare/v1.0.1...v1.0.2
[1.0.1]: https://github.com/VoxDroid/PawchiveDownloader/compare/v1.0.0...v1.0.1
[1.0.0]: https://github.com/VoxDroid/PawchiveDownloader/releases/tag/v1.0.0
