package dev.espejo.phointer

import android.app.Activity
import android.content.Context
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.os.Bundle
import android.os.PowerManager
import android.view.MotionEvent
import android.view.View
import android.view.inputmethod.BaseInputConnection
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputConnection
import android.view.inputmethod.InputMethodManager
import android.widget.Toast
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.Response
import okhttp3.WebSocket
import okhttp3.WebSocketListener
import org.json.JSONObject
import java.util.concurrent.TimeUnit

/**
 * Full-screen black touchpad surface; forwards raw multi-touch contacts to
 * the desktop. Subtle keyboard icon (top-right) toggles the soft keyboard and
 * forwards IME text to the desktop; gear icon opens the settings panel.
 */
class MainActivity : Activity() {

    private var ws: WebSocket? = null
    private var connId = 0
    private val mainHandler = android.os.Handler(android.os.Looper.getMainLooper())
    private var retryPending = false
    /** Set once the hello was sent; cleared on failure/close/destroy. */
    private var connected = false
    private var offline = false
    private lateinit var wakeLock: PowerManager.WakeLock
    private lateinit var rootView: View
    private lateinit var imeCatcher: ImeCatcher
    private var keyboardVisible = false

    // multi-touch tracking: pointerId -> [x, y]
    private val pointers = android.util.SparseArray<FloatArray>()

    private val client = OkHttpClient.Builder()
        .pingInterval(20, TimeUnit.SECONDS)
        .build()

    private val prefs
        get() = getSharedPreferences("phointer", Context.MODE_PRIVATE)
    private val serverUrl: String
        get() = prefs.getString("server", "")!!
    private val sensitivity: Float
        get() = prefs.getFloat("sens", 2f)
    private val token: String
        get() = prefs.getString("token", "")!!

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val pm = getSystemService(Context.POWER_SERVICE) as PowerManager
        wakeLock = pm.newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "phointer:ws")
        wakeLock.setReferenceCounted(false)

        val root = android.widget.FrameLayout(this)
        val pad = PadView(this)
        rootView = pad
        imeCatcher = ImeCatcher(this)
        root.addView(pad, android.widget.FrameLayout.LayoutParams(-1, -1))
        root.addView(imeCatcher, android.widget.FrameLayout.LayoutParams(1, 1))

        // keyboard icon, top-right (margin clears rounded corner)
        val kb = android.widget.ImageView(this)
        kb.setImageResource(R.drawable.ic_keyboard)
        kb.alpha = 0.4f
        kb.setPadding(dp(6), dp(6), dp(6), dp(6))
        kb.setOnClickListener { toggleKeyboard() }
        root.addView(kb, android.widget.FrameLayout.LayoutParams(
            dp(32), dp(32), android.view.Gravity.TOP or android.view.Gravity.END).also {
            it.marginEnd = dp(20); it.topMargin = dp(20)
        })

        // settings gear, top-left
        val gear = android.widget.ImageView(this)
        gear.setImageResource(R.drawable.ic_settings)
        gear.alpha = 0.4f
        gear.setPadding(dp(6), dp(6), dp(6), dp(6))
        gear.setOnClickListener { openSettings() }
        root.addView(gear, android.widget.FrameLayout.LayoutParams(
            dp(32), dp(32), android.view.Gravity.TOP or android.view.Gravity.START).also {
            it.marginStart = dp(20); it.topMargin = dp(20)
        })

        // track the real IME visibility instead of a local flag, so hiding the
        // keyboard with system Back doesn't leave the toggle out of sync
        root.setOnApplyWindowInsetsListener { _, insets ->
            keyboardVisible = if (android.os.Build.VERSION.SDK_INT >= 30) {
                insets.isVisible(android.view.WindowInsets.Type.ime())
            } else {
                @Suppress("DEPRECATION")
                val bottom = insets.systemWindowInsetBottom
                bottom > dp(120)
            }
            insets
        }

        setContentView(root)
        hideSystemBars()
        if (serverUrl.isBlank()) openSettings()
        connect()
    }

    override fun onWindowFocusChanged(hasFocus: Boolean) {
        super.onWindowFocusChanged(hasFocus)
        if (hasFocus) hideSystemBars()
    }

    private fun hideSystemBars() {
        window.insetsController?.hide(android.view.WindowInsets.Type.systemBars())
        window.insetsController?.systemBarsBehavior =
            android.view.WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
    }

    /** Settings panel: address + sensitivity slider, rounded black dialog. */
    private fun openSettings() {
        val pad = dp(20)
        val col = android.widget.LinearLayout(this).apply {
            orientation = android.widget.LinearLayout.VERTICAL
            setPadding(pad, pad, pad, pad)
            background = android.graphics.drawable.GradientDrawable().apply {
                setColor(Color.BLACK)
                setCornerRadius(dp(16).toFloat())
                setStroke(dp(1), Color.parseColor("#555555"))
            }
        }
        val title = android.widget.TextView(this).apply {
            text = "Phointer"
            setTextColor(Color.WHITE)
            textSize = 18f
            setPadding(0, 0, 0, dp(12))
        }
        val addrLabel = android.widget.TextView(this).apply {
            text = "Server address"
            setTextColor(Color.parseColor("#AAAAAA"))
        }
        val addr = android.widget.EditText(this).apply {
            setText(serverUrl)
            hint = "ws://host:port"
            inputType = android.text.InputType.TYPE_TEXT_VARIATION_URI
            setTextColor(Color.WHITE)
            setHintTextColor(Color.parseColor("#666666"))
        }
        val tokenLabel = android.widget.TextView(this).apply {
            text = "Token (optional)"
            setTextColor(Color.parseColor("#AAAAAA"))
            setPadding(0, dp(12), 0, 0)
        }
        val tokenField = android.widget.EditText(this).apply {
            setText(token)
            hint = "shared secret"
            inputType = android.text.InputType.TYPE_CLASS_TEXT or
                android.text.InputType.TYPE_TEXT_VARIATION_PASSWORD
            setTextColor(Color.WHITE)
            setHintTextColor(Color.parseColor("#666666"))
        }
        val sensLabel = android.widget.TextView(this).apply {
            text = "Sensitivity"
            setTextColor(Color.parseColor("#AAAAAA"))
            setPadding(0, dp(12), 0, 0)
        }
        val slider = android.widget.SeekBar(this).apply {
            max = 19
            progress = Math.round((sensitivity / 0.4f - 0.5f) * 2f).toInt().coerceIn(0, 19)
        }
        val sensValue = android.widget.TextView(this).apply {
            setTextColor(Color.WHITE)
            text = String.format("%.1fx", (0.5f + slider.progress * 0.5f) * 0.4f)
        }
        slider.setOnSeekBarChangeListener(object : android.widget.SeekBar.OnSeekBarChangeListener {
            override fun onProgressChanged(s: android.widget.SeekBar?, p: Int, fromUser: Boolean) {
                sensValue.text = String.format("%.1fx", (0.5f + p * 0.5f) * 0.4f)
            }
            override fun onStartTrackingTouch(s: android.widget.SeekBar?) {}
            override fun onStopTrackingTouch(s: android.widget.SeekBar?) {}
        })
        val buttons = android.widget.LinearLayout(this).apply {
            orientation = android.widget.LinearLayout.HORIZONTAL
            gravity = android.view.Gravity.END
            setPadding(0, dp(16), 0, 0)
        }
        val cancel = android.widget.Button(this).apply { setText("Cancel") }
        val save = android.widget.Button(this).apply { setText("Save") }
        buttons.addView(cancel); buttons.addView(save)
        col.addView(title); col.addView(addrLabel); col.addView(addr)
        col.addView(tokenLabel); col.addView(tokenField)
        col.addView(sensLabel); col.addView(slider); col.addView(sensValue); col.addView(buttons)

        val dialog = android.app.Dialog(this)
        dialog.setContentView(col)
        dialog.window?.setBackgroundDrawable(android.graphics.drawable.ColorDrawable(Color.TRANSPARENT))
        cancel.setOnClickListener { dialog.dismiss() }
        save.setOnClickListener {
            val sens = (0.5f + slider.progress * 0.5f) * 0.4f
            prefs.edit().putString("server", addr.text.toString().trim())
                .putString("token", tokenField.text.toString().trim())
                .putFloat("sens", sens).apply()
            dialog.dismiss()
            connect()
        }
        dialog.show()
        // wider panel: ~90% of screen width, capped at 420dp
        val w = minOf((resources.displayMetrics.widthPixels * 0.9).toInt(), dp(420))
        dialog.window?.setLayout(w, android.view.ViewGroup.LayoutParams.WRAP_CONTENT)
    }

    private fun connect() {
        if (serverUrl.isBlank()) return
        retryPending = false
        val id = ++connId
        // drop any previous socket so only one connection exists
        ws?.cancel()
        val req = Request.Builder().url(serverUrl).build()
        val socket = client.newWebSocket(req, object : WebSocketListener() {
            override fun onOpen(socket: WebSocket, response: Response) {
                if (id != connId) return
                val hello = JSONObject().put("t", "hello")
                    .put("sens", sensitivity.toDouble())
                    .put("aspect", aspect)
                if (token.isNotBlank()) hello.put("token", token)
                socket.send(hello.toString())
                wakeLock.acquire()
                connected = true
                offline = false
                android.util.Log.i("phointer", "opened, connected=true")
                runOnUiThread { toast("connected") }
            }

            override fun onMessage(socket: WebSocket, text: String) {
                // ready / pong / error — nothing needed in v1
            }

            override fun onFailure(socket: WebSocket, t: Throwable, response: Response?) {
                if (id != connId) return
                connected = false
                if (wakeLock.isHeld) wakeLock.release()
                if (!offline) {
                    offline = true
                    runOnUiThread { toast("disconnected: ${t.message}") }
                }
                scheduleReconnect()
            }

            override fun onClosed(socket: WebSocket, code: Int, reason: String) {
                if (id != connId) return
                connected = false
                if (wakeLock.isHeld) wakeLock.release()
                scheduleReconnect()
            }
        })
        ws = socket
    }

    private fun scheduleReconnect() {
        if (connId == 0 || retryPending) return
        retryPending = true
        mainHandler.postDelayed({
            if (retryPending) connect()
        }, 2000)
    }

    private fun send(json: String) {
        ws?.send(json)
    }

    /** Forward current contacts as (slot, normalised x, y). */
    private fun sendContacts() {
        val arr = org.json.JSONArray()
        for (i in 0 until pointers.size()) {
            val slot = pointers.keyAt(i)
            if (slot < 0 || slot >= 5) continue
            val p = pointers.valueAt(i)
            arr.put(org.json.JSONArray().put(slot)
                .put(p[0] / rootView.width).put(p[1] / rootView.height))
        }
        send(JSONObject().put("t", "mt").put("c", arr).toString())
    }

    private fun toast(msg: String) {
        // log so connection state is visible over adb even without the toast
        android.util.Log.i("phointer", "toast: $msg")
        runOnUiThread { Toast.makeText(this, msg, Toast.LENGTH_SHORT).show() }
    }

    private fun dp(v: Int) = (v * resources.displayMetrics.density).toInt()

    /** Current screen aspect ratio (width/height), kept fresh on rotation. */
    private var aspect = 0f
        get() = field.takeIf { it > 0f } ?: (resources.displayMetrics.let { it.widthPixels.toFloat() / it.heightPixels })

    /**
     * Set the current orientation and report it to the daemon. The virtual
     * touchpad keeps its physical size, so only the daemon's aspect needs
     * updating — no reconnect, which would otherwise fire the connect/
     * disconnect notifications on every rotation.
     */
    private fun updateAspect(newConfig: android.content.res.Configuration?) {
        // displayMetrics can lag the rotation for a fullscreen activity; the
        // config's dp dimensions are authoritative and swap with orientation
        val a = if (newConfig != null && newConfig.screenWidthDp > 0 && newConfig.screenHeightDp > 0) {
            val long = maxOf(newConfig.screenWidthDp, newConfig.screenHeightDp).toFloat()
            val short = minOf(newConfig.screenWidthDp, newConfig.screenHeightDp).toFloat()
            val r = long / short
            if (newConfig.orientation == android.content.res.Configuration.ORIENTATION_LANDSCAPE) r else 1f / r
        } else {
            resources.displayMetrics.widthPixels.toFloat() /
                resources.displayMetrics.heightPixels
        }
        if (a <= 0f || a == aspect) return
        aspect = a
        android.util.Log.i("phointer", "aspect -> $a (connected=$connected)")
        if (connected) send(JSONObject().put("t", "aspect").put("v", a.toDouble()).toString())
    }

    override fun onConfigurationChanged(newConfig: android.content.res.Configuration) {
        super.onConfigurationChanged(newConfig)
        android.util.Log.i("phointer", "config changed")
        updateAspect(newConfig)
    }

    override fun onDestroy() {
        super.onDestroy()
        connId++
        retryPending = false
        connected = false
        mainHandler.removeCallbacksAndMessages(null)
        ws?.close(1000, "bye")
        if (wakeLock.isHeld) wakeLock.release()
    }

    /** Black surface; handles touch. */
    private inner class PadView(ctx: Context) : View(ctx) {
        override fun onDraw(c: Canvas) {
            c.drawColor(Color.BLACK)
        }

        override fun onTouchEvent(event: MotionEvent): Boolean {
            // deliver motion at the touchscreen's sample rate, not batched per frame
            requestUnbufferedDispatch(event)
            val action = event.actionMasked
            when (action) {
                MotionEvent.ACTION_DOWN,
                MotionEvent.ACTION_POINTER_DOWN,
                MotionEvent.ACTION_MOVE -> {
                    for (i in 0 until event.pointerCount) {
                        pointers.put(
                            event.getPointerId(i),
                            floatArrayOf(event.getX(i), event.getY(i)),
                        )
                    }
                    sendContacts()
                }
                MotionEvent.ACTION_POINTER_UP, MotionEvent.ACTION_UP -> {
                    pointers.remove(event.getPointerId(event.actionIndex))
                    sendContacts()
                }
                MotionEvent.ACTION_CANCEL -> {
                    // system stole the gesture (edge/gesture nav etc.): release all contacts
                    pointers.clear()
                    sendContacts()
                }
            }
            return true
        }

        override fun onSizeChanged(w: Int, h: Int, oldw: Int, oldh: Int) {
            super.onSizeChanged(w, h, oldw, oldh)
            // keep system back/gesture edge swipes from stealing touches
            if (android.os.Build.VERSION.SDK_INT >= 29) {
                systemGestureExclusionRects = listOf(android.graphics.Rect(0, 0, w, h))
            }
        }
    }

    private fun toggleKeyboard() {
        val imm = getSystemService(Context.INPUT_METHOD_SERVICE) as InputMethodManager
        if (keyboardVisible) {
            imm.hideSoftInputFromWindow(imeCatcher.windowToken, 0)
        } else {
            imeCatcher.requestFocus()
            imm.showSoftInput(imeCatcher, InputMethodManager.SHOW_IMPLICIT)
        }
    }

    /** Hidden text view that captures IME input and forwards it to the desktop. */
    private inner class ImeCatcher(ctx: Context) : android.widget.TextView(ctx) {
        init {
            inputType = android.text.InputType.TYPE_CLASS_TEXT
            alpha = 0f
            isFocusable = true
            isFocusableInTouchMode = true
            isClickable = true
        }

        override fun onCheckIsTextEditor(): Boolean = true

        override fun onCreateInputConnection(outAttrs: EditorInfo): InputConnection {
            return object : BaseInputConnection(this, false) {
                override fun sendKeyEvent(event: android.view.KeyEvent): Boolean {
                    if (event.action == android.view.KeyEvent.ACTION_DOWN ||
                        event.action == android.view.KeyEvent.ACTION_UP) {
                        val name = keyCodeName(event)
                        if (name != null) {
                            send(JSONObject().put("t", "key").put("k", name)
                                .put("s", if (event.action == android.view.KeyEvent.ACTION_DOWN) 1 else 0)
                                .toString())
                        }
                    }
                    return true
                }

                override fun commitText(text: CharSequence?, newCursorPosition: Int): Boolean {
                    text?.let {
                        send(JSONObject().put("t", "text").put("s", it.toString()).toString())
                    }
                    return true
                }
            }
        }
    }

    private fun keyCodeName(event: android.view.KeyEvent): String? {
        when (event.keyCode) {
            android.view.KeyEvent.KEYCODE_ENTER -> return "enter"
            android.view.KeyEvent.KEYCODE_DEL -> return "backspace"
            android.view.KeyEvent.KEYCODE_TAB -> return "tab"
            android.view.KeyEvent.KEYCODE_ESCAPE -> return "esc"
            android.view.KeyEvent.KEYCODE_SPACE -> return "space"
            android.view.KeyEvent.KEYCODE_SHIFT_LEFT,
            android.view.KeyEvent.KEYCODE_SHIFT_RIGHT -> return "shift"
            android.view.KeyEvent.KEYCODE_CTRL_LEFT,
            android.view.KeyEvent.KEYCODE_CTRL_RIGHT -> return "ctrl"
            android.view.KeyEvent.KEYCODE_ALT_LEFT,
            android.view.KeyEvent.KEYCODE_ALT_RIGHT -> return "alt"
            android.view.KeyEvent.KEYCODE_DPAD_UP -> return "up"
            android.view.KeyEvent.KEYCODE_DPAD_DOWN -> return "down"
            android.view.KeyEvent.KEYCODE_DPAD_LEFT -> return "left"
            android.view.KeyEvent.KEYCODE_DPAD_RIGHT -> return "right"
        }
        val c = event.unicodeChar.toChar()
        return if (c in 'a'..'z' || c in '0'..'9') c.lowercaseChar().toString() else null
    }
}