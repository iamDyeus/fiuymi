# Browser

A small tabbed browser that shows a display address of your choice while your real site loads.

You set `myappdomain.com` → `stealth-startup.com` once. After that:

| What loads | What the address bar shows |
| --- | --- |
| `myappdomain.com` | `stealth-startup.com` |
| `app.myappdomain.com/signin` | `app.stealth-startup.com/signin` |
| `othersite.com/?next=https://myappdomain.com` | `othersite.com/?next=https://stealth-startup.com` |

It works in both directions: type `app.stealth-startup.com/signin` and the real page opens. Every other site shows its normal address.

## Get installers without installing anything

1. Create a **private** GitHub repository and push this folder to its `main` branch.
2. Open the **Actions** tab and wait for **Build** to finish.
3. Download `browser-Windows`, `browser-macOS`, `browser-Linux` or `browser-android` from the run page.

On the tablet, open the `.apk` and allow installing from that source. The desktop installers are unsigned, so Windows and macOS warn on first launch.

## Build it yourself

You need [Rust, Node and the Tauri prerequisites](https://v2.tauri.app/start/prerequisites/).

```sh
npm install
npm run dev            # run on this computer
npm run build          # installer in src-tauri/target/release/bundle
```

For Android, also install Android Studio with the SDK and NDK, as described on the same page:

```sh
npm run android:init   # once
npm run android:dev    # run on a connected tablet
npm run android:apk    # APK in src-tauri/gen/android/app/build/outputs/apk
```

### Windows app from Linux

`installer/windows.nsi` wraps a cross-compiled `browser.exe` and `WebView2Loader.dll` into one setup file. On Windows itself you don't need it: `npm run build` makes an installer.

## Set up before a demo

Open Settings (the sliders button), enter the real site and the display address, and save. Local servers work too: `http://localhost:3000`.

In front of people, type the display address or click its tile on the start page. Typing the real one shows it while you type.

### Replace text and images on your site

- **Text:** in Settings, under your site, choose **Add text**. Enter the real name and what to show instead. Capitals don't matter, and it also matches inside longer words, so very short names can hit other words.
- **Images:** open your site and press **F12**, or tap the image button next to Settings. Point at the logo, click it, and choose a file. It changes everywhere that image is used. Esc cancels.
- **Undo:** remove the text or image in Settings and save.

This only works on sites listed in Settings, and only changes what this app shows. The tab icon is hidden once a site has a replaced image.

Not covered: text drawn inside images, video or canvas; names split across differently styled letters; text people typed into fields; content in embedded frames. A site whose security policy (CSP `img-src`) forbids `data:` images shows an empty space instead of the replacement.

On the start page, the pencil opens **Customise**: theme, background or your own photo, and shortcuts. The star in the address bar adds the open page as a shortcut.

## Where the real domain can still show up

The app controls the address bar, tab titles, the start page, and "can't be reached" pages. It changes your pages only where you set up a replacement, so check for these:

- **Text on your pages** that you haven't replaced: emails, footers, invite links, API URLs.
- **Copy link** in the right-click menu, and headers on printed pages.
- **`alert()` and `confirm()` boxes and permission prompts** on desktop. On Android these boxes are replaced.
- **Other companies' sign-in pages**, such as "Continue to myappdomain.com" on Google.
- Anyone determined to look. This hides the name on screen; it is not a security feature.

## Known limits

- Pop-up windows open as tabs, so sign-in flows that need a pop-up to talk to its parent won't finish. Use the redirect version. Google also blocks sign-in inside embedded browsers.
- Camera, microphone and location are not available to pages on Android.
- If the display address belongs to a real site, you can't visit that site in this app while the rule is on.
- Names of well-known companies, banks and governments are refused as display addresses. The list is in `mask.rs`.

## Code map

- `src/`: toolbar, tabs, start page and settings (plain HTML, CSS and JS). `look.js` holds theme, background and shortcuts
- `src-tauri/src/mask.rs`: the masking rules and their tests
- `src-tauri/src/swap.js`: replaces text and images inside pages, and the F12 picker
- `src-tauri/src/browser.rs`: tab state and commands
- `src-tauri/src/engine_desktop.rs`: tabs on Windows, macOS and Linux
- `src-tauri/src/engine_android.rs` and `src-tauri/plugins/tabview/`: tabs on Android

To rename the app, change `productName` and `identifier` in `src-tauri/tauri.conf.json`, the window title in `engine_desktop.rs`, and `app-icon.svg` and `app-icon-android.svg` (then run `npx tauri icon app-icon.json`).
