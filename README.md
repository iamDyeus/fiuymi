# FakeItUntilYouMakeIt
A small tabbed browser that shows a display address of your choice while the real site loads.


## Features

![Show any address you like](https://github.com/user-attachments/assets/a05c7432-51a1-4663-8e81-3ec1bead680d)

![Cover your logo and name](https://github.com/user-attachments/assets/87ffde98-5a9e-4094-8c19-a66c86456fa7)

![Shortcuts, themes and backgrounds](https://github.com/user-attachments/assets/1f641431-844d-441d-af48-a1fc750f9984)



## How to use it

### Step 1: open Settings
<img width="1800" height="1073" alt="5eefa606-1f1c-4602-bd1b-1b515e2673d8" src="https://github.com/user-attachments/assets/3f0d7dc7-e8a2-49a8-bbba-9513dfd05df1" />


### Step 2: enter both addresses and save
<img width="1800" height="1896" alt="3dcc4d42-7bae-4a8d-9697-e5fc8cc9f58e" src="https://github.com/user-attachments/assets/39b2c2da-25f3-4601-b250-bd9c37023b4b" />


### Step 3: open the address you picked
<img width="1800" height="1151" alt="cf2d362e-1b93-4be2-968f-e7b2c113a1bc" src="https://github.com/user-attachments/assets/1adf75ff-9f51-4735-ba20-ebeaca0adee2" />


### Step 4: replace your app name
<img width="1800" height="1083" alt="407da900-b24b-485d-9856-39ea2d6b062c" src="https://github.com/user-attachments/assets/df17913d-2fdd-4ac3-990e-49219360d825" />

### Step 5: press F12 and click your logo
<img width="1800" height="1380" alt="1442c429-b34c-4802-8779-82ac2e0664ae" src="https://github.com/user-attachments/assets/c0194ff7-3cd2-40ac-98a3-67cbf96c0d95" />


### Step 6: ready to demo
<img width="1800" height="1343" alt="a21bd473-ff42-49d5-ad11-e61e10c961b3" src="https://github.com/user-attachments/assets/70e66369-1340-42d7-af06-9c6b4c9c2407" />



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
- Names of well-known companies, banks and governments are refused as display addresses. The list is in `mask.rs`. (though you can change it lol)

## Code map

- `src/`: toolbar, tabs, start page and settings (plain HTML, CSS and JS). `look.js` holds theme, background and shortcuts
- `src-tauri/src/mask.rs`: the masking rules and their tests
- `src-tauri/src/swap.js`: replaces text and images inside pages, and the F12 picker
- `src-tauri/src/browser.rs`: tab state and commands
- `src-tauri/src/engine_desktop.rs`: tabs on Windows, macOS and Linux
- `src-tauri/src/engine_android.rs` and `src-tauri/plugins/tabview/`: tabs on Android

To rename the app, change `productName` and `identifier` in `src-tauri/tauri.conf.json`, the window title in `engine_desktop.rs`, and `app-icon.svg` and `app-icon-android.svg` (then run `npx tauri icon app-icon.json`).
