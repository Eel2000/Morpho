package dev.morpho

import android.graphics.Rect
import android.os.Build
import android.os.Bundle
import android.view.MotionEvent
import android.view.View
import android.view.accessibility.AccessibilityEvent
import android.view.accessibility.AccessibilityManager
import android.view.accessibility.AccessibilityNodeInfo
import android.view.accessibility.AccessibilityNodeProvider
import java.lang.ref.WeakReference

/**
 * TalkBack's view of a Morpho app (docs/polish.md §11). Morpho draws with
 * Skia, so the surface is one view; this provider gives it one virtual
 * child per node Rust reports (`App::accessibility_nodes`): its text, role,
 * state and bounds, and performs TalkBack's double tap through Rust.
 *
 * Rust calls [changed] after a frame whose nodes differ, only while a
 * screen reader is on.
 */
internal object MorphoAccessibility {
    private var view: WeakReference<View>? = null
    private var nodes: List<Node>? = null
    private var focused = View.NO_ID
    private var hovered = View.NO_ID

    class Node(
        val id: Long,
        val bounds: Rect,
        val role: String,
        val flags: String,
        val label: String,
        val value: String,
        val hint: String,
    ) {
        /** Android's virtual view ids are ints: the node's slot index. */
        val virtualId: Int get() = (id and 0x7fffffff).toInt()
    }

    fun attach(view: View) {
        this.view = WeakReference(view)
        val manager = view.context.getSystemService(AccessibilityManager::class.java)
        if (manager != null) {
            MorphoNative.nativeAccessibilityEnabled(manager.isEnabled)
            manager.addAccessibilityStateChangeListener { on ->
                MorphoNative.nativeAccessibilityEnabled(on)
                if (on) changed()
            }
        }
    }

    /** The nodes changed (Rust, after a frame). */
    @JvmStatic
    fun changed() {
        nodes = null
        val v = view?.get() ?: return
        val event = obtainEvent(AccessibilityEvent.TYPE_WINDOW_CONTENT_CHANGED)
        event.contentChangeTypes = AccessibilityEvent.CONTENT_CHANGE_TYPE_SUBTREE
        event.setSource(v)
        v.parent?.requestSendAccessibilityEvent(v, event)
    }

    private fun nodes(): List<Node> {
        nodes?.let { return it }
        val text = MorphoNative.nativeAccessibilityNodes() ?: return emptyList()
        val parsed =
            text
                .lineSequence()
                .filter { it.isNotEmpty() }
                .mapNotNull { line ->
                    val f = line.split('\u001f')
                    if (f.size < 10) return@mapNotNull null
                    val x = f[1].toFloat()
                    val y = f[2].toFloat()
                    val w = f[3].toFloat()
                    val h = f[4].toFloat()
                    Node(
                        f[0].toLong(),
                        Rect(x.toInt(), y.toInt(), (x + w).toInt(), (y + h).toInt()),
                        f[5],
                        f[6],
                        f[7],
                        f[8],
                        f[9],
                    )
                }.toList()
        nodes = parsed
        return parsed
    }

    private fun node(virtualId: Int): Node? = nodes().firstOrNull { it.virtualId == virtualId }

    /** The smallest node under (x, y), view pixels. */
    private fun nodeAt(
        x: Float,
        y: Float,
    ): Node? =
        nodes()
            .filter { it.bounds.contains(x.toInt(), y.toInt()) }
            .minByOrNull { it.bounds.width().toLong() * it.bounds.height() }

    @Suppress("DEPRECATION") // obtain() before API 30
    private fun obtainEvent(type: Int): AccessibilityEvent =
        if (Build.VERSION.SDK_INT >= 30) AccessibilityEvent(type) else AccessibilityEvent.obtain(type)

    private fun send(
        virtualId: Int,
        type: Int,
    ) {
        val v = view?.get() ?: return
        val event = obtainEvent(type)
        event.packageName = v.context.packageName
        event.setSource(v, virtualId)
        node(virtualId)?.let {
            event.className = className(it.role)
            event.text.add(it.label)
        }
        v.parent?.requestSendAccessibilityEvent(v, event)
    }

    /** Touch exploration: TalkBack moves its focus to the node under the finger. */
    fun hover(event: MotionEvent): Boolean {
        val manager = view?.get()?.context?.getSystemService(AccessibilityManager::class.java)
        if (manager == null || !manager.isTouchExplorationEnabled) return false
        val at = nodeAt(event.x, event.y)?.virtualId ?: View.NO_ID
        when (event.action) {
            MotionEvent.ACTION_HOVER_ENTER, MotionEvent.ACTION_HOVER_MOVE -> {
                if (at != hovered) {
                    if (at != View.NO_ID) send(at, AccessibilityEvent.TYPE_VIEW_HOVER_ENTER)
                    if (hovered != View.NO_ID) send(hovered, AccessibilityEvent.TYPE_VIEW_HOVER_EXIT)
                    hovered = at
                }
            }

            MotionEvent.ACTION_HOVER_EXIT -> {
                if (hovered != View.NO_ID) send(hovered, AccessibilityEvent.TYPE_VIEW_HOVER_EXIT)
                hovered = View.NO_ID
            }
        }
        return true
    }

    private fun className(role: String): String =
        when (role) {
            "button", "link" -> "android.widget.Button"
            "textfield" -> "android.widget.EditText"
            "switch" -> "android.widget.Switch"
            "checkbox" -> "android.widget.CheckBox"
            "radio" -> "android.widget.RadioButton"
            "slider" -> "android.widget.SeekBar"
            "progress" -> "android.widget.ProgressBar"
            "image" -> "android.widget.ImageView"
            "tab" -> "android.widget.TabWidget"
            else -> "android.widget.TextView"
        }

    val provider =
        object : AccessibilityNodeProvider() {
            @Suppress("DEPRECATION") // obtain() and setBoundsInParent() before API 30
            override fun createAccessibilityNodeInfo(virtualViewId: Int): AccessibilityNodeInfo? {
                val v = view?.get() ?: return null
                if (virtualViewId == View.NO_ID) {
                    val info = AccessibilityNodeInfo.obtain(v)
                    v.onInitializeAccessibilityNodeInfo(info)
                    for (n in nodes()) info.addChild(v, n.virtualId)
                    return info
                }
                val n = node(virtualViewId) ?: return null
                val info = AccessibilityNodeInfo.obtain(v, virtualViewId)
                info.packageName = v.context.packageName
                info.className = className(n.role)
                info.setParent(v)
                info.setSource(v, virtualViewId)
                info.setBoundsInParent(n.bounds)
                val onScreen = IntArray(2)
                v.getLocationOnScreen(onScreen)
                val screen = Rect(n.bounds)
                screen.offset(onScreen[0], onScreen[1])
                info.setBoundsInScreen(screen)
                info.isVisibleToUser = Rect.intersects(n.bounds, Rect(0, 0, v.width, v.height))
                info.isEnabled = true
                info.isFocusable = true
                info.isImportantForAccessibility = true
                if (n.role == "textfield") {
                    info.isEditable = true
                    info.hintText = n.label
                    info.text = n.value
                    info.isPassword = 'p' in n.flags
                    info.isFocused = 'f' in n.flags
                } else {
                    info.text = n.label
                }
                if (n.value.isNotEmpty() && n.role != "textfield") {
                    if (Build.VERSION.SDK_INT >= 30) {
                        info.stateDescription = n.value
                    } else {
                        info.text = "${n.label}, ${n.value}"
                    }
                }
                if (n.hint.isNotEmpty() && n.role != "textfield") info.hintText = n.hint
                if (Build.VERSION.SDK_INT >= 28 && n.role == "header") info.isHeading = true
                if ('c' in n.flags || 'u' in n.flags) {
                    info.isCheckable = true
                    info.isChecked = 'c' in n.flags
                }
                info.isSelected = 's' in n.flags
                if ('a' in n.flags) {
                    info.isClickable = true
                    info.addAction(AccessibilityNodeInfo.AccessibilityAction.ACTION_CLICK)
                }
                info.isAccessibilityFocused = focused == virtualViewId
                info.addAction(
                    if (focused == virtualViewId) {
                        AccessibilityNodeInfo.AccessibilityAction.ACTION_CLEAR_ACCESSIBILITY_FOCUS
                    } else {
                        AccessibilityNodeInfo.AccessibilityAction.ACTION_ACCESSIBILITY_FOCUS
                    },
                )
                return info
            }

            override fun performAction(
                virtualViewId: Int,
                action: Int,
                arguments: Bundle?,
            ): Boolean {
                val v = view?.get() ?: return false
                if (virtualViewId == View.NO_ID) return v.performAccessibilityAction(action, arguments)
                val n = node(virtualViewId) ?: return false
                return when (action) {
                    AccessibilityNodeInfo.ACTION_CLICK -> {
                        val done = MorphoNative.nativeAccessibilityAction(n.id, 0)
                        if (done) send(virtualViewId, AccessibilityEvent.TYPE_VIEW_CLICKED)
                        done
                    }

                    AccessibilityNodeInfo.ACTION_ACCESSIBILITY_FOCUS -> {
                        if (focused == virtualViewId) return false
                        if (focused != View.NO_ID) {
                            send(focused, AccessibilityEvent.TYPE_VIEW_ACCESSIBILITY_FOCUS_CLEARED)
                        }
                        focused = virtualViewId
                        v.invalidate()
                        send(virtualViewId, AccessibilityEvent.TYPE_VIEW_ACCESSIBILITY_FOCUSED)
                        true
                    }

                    AccessibilityNodeInfo.ACTION_CLEAR_ACCESSIBILITY_FOCUS -> {
                        if (focused != virtualViewId) return false
                        focused = View.NO_ID
                        v.invalidate()
                        send(virtualViewId, AccessibilityEvent.TYPE_VIEW_ACCESSIBILITY_FOCUS_CLEARED)
                        true
                    }

                    else -> {
                        false
                    }
                }
            }

            override fun findFocus(focus: Int): AccessibilityNodeInfo? =
                if (focus == AccessibilityNodeInfo.FOCUS_ACCESSIBILITY && focused != View.NO_ID) {
                    createAccessibilityNodeInfo(focused)
                } else {
                    null
                }
        }
}
