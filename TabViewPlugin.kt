package app.pane.tabview

import android.annotation.SuppressLint
import android.app.Activity
import android.app.AlertDialog
import android.app.DownloadManager
import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.Color
import android.net.Uri
import android.os.Environment
import android.os.Message
import android.view.View
import android.view.ViewGroup
import android.webkit.CookieManager
import android.webkit.JsPromptResult
import android.webkit.JsResult
import android.webkit.URLUtil
import android.webkit.ValueCallback
import android.webkit.WebChromeClient
import android.webkit.WebResourceError
import android.webkit.WebResourceRequest
import android.webkit.WebSettings
import android.webkit.WebView
import android.webkit.WebViewClient
import android.widget.EditText
import android.widget.FrameLayout
import androidx.activity.OnBackPressedCallback
import androidx.activity.result.ActivityResultLauncher
import androidx.activity.result.contract.ActivityResultContracts
import androidx.appcompat.app.AppCompatActivity
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.webkit.ScriptHandler
import androidx.webkit.WebViewCompat
import androidx.webkit.WebViewFeature
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Channel
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import kotlin.math.roundToInt
import org.json.JSONObject

@InvokeArg
class StartArgs {
    lateinit var events: Channel
    var key: String = ""
    var script: String = ""
}

@InvokeArg
class TabArgs {
    var id: Int = 0
    var url: String = ""
    var action: String = ""
    var top: Double = 0.0
    var script: String = ""
}

/** Browser tabs as native WebViews stacked over the toolbar UI. */
@TauriPlugin
class TabViewPlugin(private val activity: Activity) : Plugin(activity) {
    private val tabs = HashMap<Int, WebView>()
    /** Address behind each tab that currently shows [ERROR_PAGE]. */
    private val failed = HashMap<Int, String>()
    /** `swap.js`, and its registration in each tab. */
    private var script = ""
    private val scripts = HashMap<Int, ScriptHandler>()
    private var key = ""
    private var visible = 0
    private var events: Channel? = null
    private var pickedFiles: ValueCallback<Array<Uri>>? = null
    private lateinit var filePicker: ActivityResultLauncher<Intent>

    private val root: FrameLayout
        get() = activity.findViewById(android.R.id.content)

    private val onBack = object : OnBackPressedCallback(true) {
        override fun handleOnBackPressed() {
            val page = tabs[visible]
            when {
                page != null && page.canGoBack() -> page.goBack()
                // Nothing to go back to: behave like other browsers and leave tabs alive.
                page != null -> activity.moveTaskToBack(true)
                // Start page or settings: the UI decides (it closes settings first).
                else -> emit(0, "shortcut", "escape")
            }
        }
    }

    // --- Commands, called from engine_android.rs ---

    @Command
    fun start(invoke: Invoke) {
        val args = invoke.parseArgs(StartArgs::class.java)
        onUi(invoke) {
            val first = events == null
            events = args.events
            key = args.key
            script = args.script
            if (first) setUpActivity()
        }
    }

    @Command
    fun create(invoke: Invoke) {
        val args = invoke.parseArgs(TabArgs::class.java)
        onUi(invoke) {
            val page = newPage(args.id)
            tabs[args.id] = page
            addScript(args.id, page)
            page.visibility = View.GONE
            root.addView(page, FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT))
            page.loadUrl(args.url)
        }
    }

    @Command
    fun navigate(invoke: Invoke) {
        val args = invoke.parseArgs(TabArgs::class.java)
        onUi(invoke) { tabs[args.id]?.loadUrl(args.url) }
    }

    @Command
    fun close(invoke: Invoke) {
        val args = invoke.parseArgs(TabArgs::class.java)
        onUi(invoke) {
            failed.remove(args.id)
            scripts.remove(args.id)
            tabs.remove(args.id)?.let {
                root.removeView(it)
                it.destroy()
            }
        }
    }

    @Command
    fun act(invoke: Invoke) {
        val args = invoke.parseArgs(TabArgs::class.java)
        onUi(invoke) {
            val page = tabs[args.id]
            when (args.action) {
                "back" -> page?.goBack()
                "forward" -> page?.goForward()
                "reload" -> failed.remove(args.id)?.let { page?.loadUrl(it) } ?: page?.reload()
                "stop" -> page?.stopLoading()
            }
        }
    }

    @Command
    fun swaps(invoke: Invoke) {
        val args = invoke.parseArgs(TabArgs::class.java)
        onUi(invoke) {
            script = args.script
            for ((id, page) in tabs) addScript(id, page)
        }
    }

    @Command
    fun eval(invoke: Invoke) {
        val args = invoke.parseArgs(TabArgs::class.java)
        onUi(invoke) { tabs[args.id]?.evaluateJavascript(args.script, null) }
    }

    /** Shows tab `id` (0 = none) below a toolbar `top` CSS pixels tall. */
    @Command
    fun arrange(invoke: Invoke) {
        val args = invoke.parseArgs(TabArgs::class.java)
        onUi(invoke) {
            visible = args.id
            val top = (args.top * activity.resources.displayMetrics.density).roundToInt()
            for ((id, page) in tabs) {
                val params = page.layoutParams as FrameLayout.LayoutParams
                if (params.topMargin != top) {
                    params.topMargin = top
                    page.layoutParams = params
                }
                page.visibility = if (id == args.id) View.VISIBLE else View.GONE
            }
        }
    }

    // --- Set-up ---

    private fun setUpActivity() {
        val compat = activity as AppCompatActivity
        filePicker = compat.activityResultRegistry.register(
            "pane-file-picker", ActivityResultContracts.StartActivityForResult()
        ) { result ->
            pickedFiles?.onReceiveValue(WebChromeClient.FileChooserParams.parseResult(result.resultCode, result.data))
            pickedFiles = null
        }
        compat.onBackPressedDispatcher.addCallback(compat, onBack)

        // Android 15+ draws apps behind the status bar and keyboard. Keep both the toolbar and the
        // pages clear of them, whatever the device.
        root.setBackgroundColor(Color.parseColor("#17191e")) // same as the tab strip
        WindowCompat.getInsetsController(activity.window, root).isAppearanceLightStatusBars = false
        ViewCompat.setOnApplyWindowInsetsListener(root) { view, insets ->
            val bars = insets.getInsets(
                WindowInsetsCompat.Type.systemBars() or
                    WindowInsetsCompat.Type.displayCutout() or
                    WindowInsetsCompat.Type.ime()
            )
            view.setPadding(bars.left, bars.top, bars.right, bars.bottom)
            WindowInsetsCompat.CONSUMED
        }
        ViewCompat.requestApplyInsets(root)
    }

    private val runsEarly: Boolean
        get() = WebViewFeature.isFeatureSupported(WebViewFeature.DOCUMENT_START_SCRIPT)

    private fun addScript(id: Int, page: WebView) {
        if (!runsEarly) return // old WebView: PageClient runs it instead, slightly later
        scripts.remove(id)?.remove()
        scripts[id] = WebViewCompat.addDocumentStartJavaScript(page, script, setOf("*"))
    }

    @SuppressLint("SetJavaScriptEnabled")
    private fun newPage(id: Int): WebView {
        val page = WebView(activity)
        page.settings.apply {
            javaScriptEnabled = true
            domStorageEnabled = true
            javaScriptCanOpenWindowsAutomatically = false
            setSupportMultipleWindows(true) // so target="_blank" reaches onCreateWindow
            builtInZoomControls = true
            displayZoomControls = false
            useWideViewPort = true
            loadWithOverviewMode = true
            mixedContentMode = WebSettings.MIXED_CONTENT_COMPATIBILITY_MODE
            allowFileAccess = false
            allowContentAccess = false
        }
        // Many sign-in flows need these, and Chrome allows them within a site too.
        CookieManager.getInstance().setAcceptThirdPartyCookies(page, true)
        page.webViewClient = PageClient(id)
        page.webChromeClient = PageChrome(id)
        page.setDownloadListener { url, userAgent, disposition, mime, _ -> download(id, url, userAgent, disposition, mime) }
        return page
    }

    private fun download(id: Int, url: String, userAgent: String?, disposition: String?, mime: String?) {
        if (!URLUtil.isNetworkUrl(url)) return emit(id, "notice", "This file can't be downloaded here")
        val name = URLUtil.guessFileName(url, disposition, mime)
        try {
            val request = DownloadManager.Request(Uri.parse(url))
                .setTitle(name)
                .setMimeType(mime)
                .setNotificationVisibility(DownloadManager.Request.VISIBILITY_VISIBLE_NOTIFY_COMPLETED)
                .setDestinationInExternalPublicDir(Environment.DIRECTORY_DOWNLOADS, name)
                .addRequestHeader("User-Agent", userAgent ?: "")
            CookieManager.getInstance().getCookie(url)?.let { request.addRequestHeader("Cookie", it) }
            (activity.getSystemService(Context.DOWNLOAD_SERVICE) as DownloadManager).enqueue(request)
            emit(id, "notice", "Downloading $name")
        } catch (e: Exception) {
            emit(id, "notice", "$name did not download")
        }
    }

    // --- What pages do ---

    private inner class PageClient(private val id: Int) : WebViewClient() {
        override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest): Boolean {
            val uri = request.url
            return when (uri.scheme) {
                "http", "https", "about", "blob", "data", "javascript" -> false
                "tel", "mailto", "sms", "geo" -> {
                    try {
                        activity.startActivity(Intent(Intent.ACTION_VIEW, uri))
                    } catch (e: Exception) {
                        emit(id, "notice", "No app can open that link")
                    }
                    true
                }
                "pane-key" -> {
                    if (uri.host == key && uri.path == "/picked") {
                        view.evaluateJavascript(TAKE_SCRIPT) { json ->
                            if (json != null && json != "null") emit(id, "picked", JSONObject(json))
                        }
                    }
                    true
                }
                else -> true // never let a page launch arbitrary apps
            }
        }

        override fun onPageStarted(view: WebView, url: String, favicon: Bitmap?) {
            if (!runsEarly) view.evaluateJavascript(script, null)
            emit(id, "started", url)
            history(view)
        }

        override fun onPageFinished(view: WebView, url: String) {
            if (view.title != ERROR_TITLE) failed.remove(id)
            if (!runsEarly) view.evaluateJavascript(script, null)
            emit(id, "finished", url)
            history(view)
            view.evaluateJavascript(ICON_SCRIPT) { json ->
                emit(id, "icon", json?.trim('"') ?: "")
            }
        }

        // Also fires for history.pushState, i.e. navigation inside single-page apps.
        override fun doUpdateVisitedHistory(view: WebView, url: String, isReload: Boolean) {
            emit(id, "url", url)
            history(view)
        }

        // The stock error page prints the real address, so replace it with our own.
        override fun onReceivedError(view: WebView, request: WebResourceRequest, error: WebResourceError) {
            if (!request.isForMainFrame) return
            val url = request.url.toString()
            failed[id] = url
            view.loadDataWithBaseURL(url, ERROR_PAGE, "text/html", "utf-8", url)
        }

        private fun history(view: WebView) {
            val state = JSObject()
            state.put("back", view.canGoBack())
            state.put("forward", view.canGoForward())
            emit(id, "history", state)
        }
    }

    private inner class PageChrome(private val id: Int) : WebChromeClient() {
        private var fullscreen: View? = null
        private var fullscreenDone: CustomViewCallback? = null

        override fun onReceivedTitle(view: WebView, title: String?) {
            emit(id, "title", title ?: "")
        }

        override fun onCreateWindow(view: WebView, isDialog: Boolean, isUserGesture: Boolean, resultMsg: Message): Boolean {
            if (!isUserGesture) return false
            // Android only reveals the address once a WebView starts loading it: use a throwaway one.
            val probe = WebView(activity)
            probe.webViewClient = object : WebViewClient() {
                override fun shouldOverrideUrlLoading(probe: WebView, request: WebResourceRequest): Boolean {
                    emit(id, "open", request.url.toString())
                    probe.post { probe.destroy() }
                    return true
                }
            }
            (resultMsg.obj as WebView.WebViewTransport).webView = probe
            resultMsg.sendToTarget()
            return true
        }

        override fun onShowFileChooser(view: WebView, callback: ValueCallback<Array<Uri>>, params: FileChooserParams): Boolean {
            pickedFiles?.onReceiveValue(null)
            pickedFiles = callback
            return try {
                filePicker.launch(params.createIntent())
                true
            } catch (e: Exception) {
                pickedFiles = null
                false
            }
        }

        // The stock dialogs are titled "The page at <real address> says".
        override fun onJsAlert(view: WebView, url: String, message: String, result: JsResult): Boolean {
            dialog(message, result).setNegativeButton(null, null).show()
            return true
        }

        override fun onJsConfirm(view: WebView, url: String, message: String, result: JsResult): Boolean {
            dialog(message, result).show()
            return true
        }

        override fun onJsPrompt(view: WebView, url: String, message: String, defaultValue: String?, result: JsPromptResult): Boolean {
            val input = EditText(activity)
            input.setText(defaultValue ?: "")
            dialog(message, result)
                .setView(input)
                .setPositiveButton(android.R.string.ok) { _, _ -> result.confirm(input.text.toString()) }
                .show()
            return true
        }

        override fun onJsBeforeUnload(view: WebView, url: String, message: String, result: JsResult): Boolean {
            dialog("Leave this page? Changes you made may not be saved.", result).show()
            return true
        }

        private fun dialog(message: String, result: JsResult): AlertDialog.Builder =
            AlertDialog.Builder(activity)
                .setMessage(message)
                .setPositiveButton(android.R.string.ok) { _, _ -> result.confirm() }
                .setNegativeButton(android.R.string.cancel) { _, _ -> result.cancel() }
                .setOnCancelListener { result.cancel() }

        // Full-screen video.
        override fun onShowCustomView(view: View, callback: CustomViewCallback) {
            fullscreen = view
            fullscreenDone = callback
            view.setBackgroundColor(Color.BLACK)
            root.addView(view, FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT))
        }

        override fun onHideCustomView() {
            fullscreen?.let { root.removeView(it) }
            fullscreen = null
            fullscreenDone?.onCustomViewHidden()
            fullscreenDone = null
        }
    }

    // --- Helpers ---

    /** Runs `work` on the UI thread, then answers the Rust side, which is waiting. */
    private fun onUi(invoke: Invoke, work: () -> Unit) {
        activity.runOnUiThread {
            try {
                work()
                invoke.resolve()
            } catch (e: Exception) {
                invoke.reject(e.message ?: "Tab error")
            }
        }
    }

    private fun emit(id: Int, kind: String, value: Any) {
        val message = JSObject()
        message.put("id", id)
        message.put("kind", kind)
        message.put("value", value)
        events?.send(message)
    }

    private companion object {
        const val TAKE_SCRIPT = "window[Symbol.for('browser.swap')]?.take() ?? null"
        const val ICON_SCRIPT =
            "(function(){var l=document.querySelectorAll('link[rel~=\"icon\"]');" +
                "return l.length?l[l.length-1].href:location.origin+'/favicon.ico'})()"

        const val ERROR_TITLE = "Page not available"
        const val ERROR_PAGE =
            "<!doctype html><meta name=viewport content='width=device-width'><title>$ERROR_TITLE</title>" +
                "<body style='font:16px sans-serif;max-width:32rem;margin:18vh auto;padding:0 24px'>" +
                "<h1 style='font-size:24px'>This page can’t be reached</h1><p>Check your connection, then reload.</p>"
    }
}
