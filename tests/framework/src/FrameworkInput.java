import android.content.ContextWrapper;
import android.content.pm.ApplicationInfo;
import android.content.res.Resources;
import android.os.Binder;
import android.os.Handler;
import android.os.Looper;
import android.os.Parcel;
import android.os.ParcelFileDescriptor;
import android.system.Os;
import android.system.OsConstants;
import android.text.InputType;
import android.view.InputChannel;
import android.view.InputEvent;
import android.view.InputEventReceiver;
import android.view.KeyEvent;
import android.view.MotionEvent;
import android.view.View;
import android.view.inputmethod.EditorInfo;
import android.view.inputmethod.InputConnection;
import android.widget.Button;
import android.widget.EditText;
import android.widget.LinearLayout;

import java.io.FileDescriptor;

/**
 * The framework's input path in an app process (ADR 0053), run by
 * andruna-app --framework --adopt-handles with the app's end of an
 * InputChannel pipe the test passes as a handle (crates/andruna-app/tests/
 * input.rs). The channel is wrapped in an {@link InputChannel} as the
 * system server does for addToDisplay (java/services InputChannels), and
 * an {@link InputEventReceiver} on this thread's Looper consumes what the
 * test publishes: the framework's JNI (android_view_InputEventReceiver,
 * libinput's InputConsumer) builds KeyEvent and MotionEvent objects and
 * sends the finished signals back.
 *
 * <p>Each event is printed as one line (FOCUS, KEY, MOTION). When the
 * widgets can be made (they need libhwui's natives for their render nodes
 * and paints), the events also go to a layout with a Button and an
 * EditText: a tap on the button prints CLICK, and text committed through
 * the EditText's InputConnection (what the input method service's
 * IRemoteInputConnection calls end in) prints TEXT. Escape ends the
 * program.
 */
public class FrameworkInput {
    private static LinearLayout sRoot;
    private static Button sButton;
    private static EditText sEdit;
    private static Handler sHandler;

    private static void out(String s) {
        System.out.println(s);
        System.out.flush();
    }

    /** As org.andruna.server.InputChannels.fromFd. */
    static InputChannel channel(String name, FileDescriptor fd) throws Exception {
        Parcel p = Parcel.obtain();
        try (ParcelFileDescriptor pfd = ParcelFileDescriptor.dup(fd)) {
            p.writeInt(1);
            int start = p.dataPosition();
            p.writeInt(0);
            p.writeString(name);
            p.writeTypedObject(pfd, 0);
            p.writeStrongBinder(new Binder());
            int end = p.dataPosition();
            p.setDataPosition(start);
            p.writeInt(end - start);
            p.setDataPosition(0);
            InputChannel c = new InputChannel();
            c.readFromParcel(p);
            return c;
        } finally {
            p.recycle();
        }
    }

    /** A Context for widgets without an application: the system resources. */
    static final class TestContext extends ContextWrapper {
        private final Resources mRes = Resources.getSystem();
        private final Resources.Theme mTheme;
        private final ApplicationInfo mInfo = new ApplicationInfo();

        TestContext() {
            super(null);
            mTheme = mRes.newTheme();
            mTheme.applyStyle(android.R.style.Theme_DeviceDefault_Light_NoActionBar, true);
            mInfo.packageName = "org.andruna.test.input";
            mInfo.targetSdkVersion = 37;
        }

        @Override
        public Resources getResources() {
            return mRes;
        }

        @Override
        public Resources.Theme getTheme() {
            return mTheme;
        }

        @Override
        public ApplicationInfo getApplicationInfo() {
            return mInfo;
        }

        @Override
        public String getPackageName() {
            return mInfo.packageName;
        }

        @Override
        public String getOpPackageName() {
            return mInfo.packageName;
        }

        @Override
        public android.content.Context getApplicationContext() {
            return this;
        }

        @Override
        public ClassLoader getClassLoader() {
            return FrameworkInput.class.getClassLoader();
        }

        @Override
        public Looper getMainLooper() {
            return Looper.myLooper();
        }

        @Override
        public Object getSystemService(String name) {
            return null;
        }

        @Override
        public boolean isUiContext() {
            return true;
        }

        @Override
        public int getUserId() {
            return 0;
        }

        @Override
        public int getDeviceId() {
            return 0;
        }
    }

    /** The button and the text field, laid out as a window would. */
    static void makeViews() {
        TestContext ctx = new TestContext();
        sRoot = new LinearLayout(ctx);
        sRoot.setOrientation(LinearLayout.VERTICAL);
        sButton = new Button(ctx);
        sButton.setText("OK");
        sButton.setOnClickListener(v -> out("CLICK button"));
        sEdit = new EditText(ctx);
        sEdit.setInputType(InputType.TYPE_CLASS_TEXT);
        sRoot.addView(sButton, new LinearLayout.LayoutParams(400, 200));
        sRoot.addView(sEdit, new LinearLayout.LayoutParams(400, 200));
        int w = View.MeasureSpec.makeMeasureSpec(800, View.MeasureSpec.EXACTLY);
        int h = View.MeasureSpec.makeMeasureSpec(600, View.MeasureSpec.EXACTLY);
        sRoot.measure(w, h);
        sRoot.layout(0, 0, 800, 600);
        out("VIEWS button=" + sButton.getLeft() + "," + sButton.getTop() + ","
                + sButton.getRight() + "," + sButton.getBottom()
                + " edit=" + sEdit.getLeft() + "," + sEdit.getTop() + ","
                + sEdit.getRight() + "," + sEdit.getBottom());
    }

    /**
     * Runs what the views posted (a detached view queues its posts, the
     * button's click among them, until it is attached; ViewRootImpl runs
     * them on attach).
     */
    static void runViewQueues() {
        try {
            java.lang.reflect.Method q = View.class.getDeclaredMethod("getRunQueue");
            q.setAccessible(true);
            for (View v : new View[] {sRoot, sButton, sEdit}) {
                Object queue = q.invoke(v);
                queue.getClass().getMethod("executeActions", Handler.class)
                        .invoke(queue, sHandler);
            }
        } catch (ReflectiveOperationException e) {
            out("VIEWS no run queue: " + e);
        }
    }

    static final class Receiver extends InputEventReceiver {
        Receiver(InputChannel c, Looper l) {
            super(c, l);
        }

        @Override
        public void onFocusEvent(boolean hasFocus) {
            out("FOCUS " + (hasFocus ? 1 : 0));
        }

        @Override
        public void onInputEvent(InputEvent event) {
            boolean quit = false;
            boolean handled = true;
            if (event instanceof KeyEvent k) {
                out("KEY " + k.getAction() + " " + KeyEvent.keyCodeToString(k.getKeyCode())
                        + " " + k.getScanCode() + " " + k.getMetaState() + " "
                        + k.getRepeatCount() + " " + k.getDeviceId() + " 0x"
                        + Integer.toHexString(k.getSource()));
                quit = k.getKeyCode() == KeyEvent.KEYCODE_ESCAPE
                        && k.getAction() == KeyEvent.ACTION_UP;
                if (sRoot != null && !quit) {
                    handled = sRoot.dispatchKeyEvent(k);
                }
            } else if (event instanceof MotionEvent m) {
                out("MOTION " + m.getActionMasked() + " " + m.getPointerCount() + " "
                        + m.getX() + " " + m.getY() + " " + m.getRawX() + " " + m.getRawY()
                        + " " + m.getHistorySize() + " 0x" + Integer.toHexString(m.getSource())
                        + " " + m.getButtonState() + " " + m.getToolType(0));
                if (sRoot != null && m.isFromSource(android.view.InputDevice.SOURCE_TOUCHSCREEN)) {
                    handled = sRoot.dispatchTouchEvent(m);
                    runViewQueues();
                }
            }
            finishInputEvent(event, handled);
            if (quit) {
                dispose();
                Looper.myLooper().quitSafely();
            }
        }
    }

    public static void main(String[] args) throws Exception {
        // args[0] is the class name (app_process convention), then the
        // handle of the app's end of the channel.
        long handle = Long.parseLong(args[args.length - 1]);
        Looper.prepare();
        sHandler = new Handler(Looper.myLooper());
        FileDescriptor fd = Os.open("/dev/andruna-handle/" + handle,
                OsConstants.O_RDWR | OsConstants.O_CLOEXEC, 0);
        InputChannel ch = channel("framework-input-test", fd);
        Os.close(fd);
        try {
            makeViews();
        } catch (Throwable t) {
            sRoot = null;
            out("VIEWS unavailable: " + t);
        }
        // The receiver takes the channel over; its name is read first.
        String name = ch.getName();
        Receiver r = new Receiver(ch, Looper.myLooper());
        out("READY " + name);
        if (sEdit != null) {
            // The text the input method service delivers: committed through
            // the EditText's own InputConnection, as RemoteInputConnectionImpl
            // does on the UI thread for IRemoteInputConnection.commitText.
            sHandler.post(() -> {
                EditorInfo info = new EditorInfo();
                InputConnection ic = sEdit.onCreateInputConnection(info);
                ic.setComposingText("שָ", 1);
                ic.commitText("שלום", 1);
                ic.finishComposingText();
                out("TEXT " + sEdit.getText() + " inputType=0x"
                        + Integer.toHexString(info.inputType));
            });
        }
        Looper.loop();
        out("DONE");
        System.exit(0);
    }
}
