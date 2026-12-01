package org.andruna.server;

import android.os.Binder;
import android.os.IBinder;
import android.os.Parcel;
import android.os.ParcelFileDescriptor;
import android.view.InputChannel;

import java.io.FileDescriptor;
import java.io.IOException;

/**
 * {@link InputChannel}s on the compositor's pipes (ADR 0053): sysd creates
 * a window's channel ({@code WindowManager::input_channel}) and passes the
 * app's end to the system server as a handle, which is opened as a
 * sequenced-packet socket ({@code /dev/andruna-handle/<value>}, ADR 0089)
 * and wrapped here in the {@code InputChannel} that
 * {@code IWindowSession.addToDisplay} returns. Binder carries it to the app
 * as its pipe; the app's InputEventReceiver reads it unmodified.
 *
 * <p>An InputChannel has no public constructor from a descriptor; it is
 * read from the parcel layout of libinput's {@code InputChannelCore}
 * ({@code name}, {@code fd} as a ParcelFileDescriptor, {@code token}),
 * which is what {@code InputChannel.readFromParcel} expects after its
 * "initialized" flag.
 */
public final class InputChannels {
    private InputChannels() {}

    /** An InputChannel on {@code fd} (duplicated; the caller keeps its own). */
    public static InputChannel fromFd(String name, FileDescriptor fd, IBinder token)
            throws IOException {
        Parcel p = Parcel.obtain();
        try (ParcelFileDescriptor pfd = ParcelFileDescriptor.dup(fd)) {
            p.writeInt(1);
            // A structured parcelable: its size (patched below), then the
            // fields in declaration order.
            int start = p.dataPosition();
            p.writeInt(0);
            p.writeString(name);
            p.writeTypedObject(pfd, 0);
            p.writeStrongBinder(token != null ? token : new Binder());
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

    /** Linux's {@code O_PATH} (not in {@code OsConstants}). */
    private static final int O_PATH = 010000000;

    /**
     * An InputChannel on a pipe handle sysd passed (ADR 0089), to hand to the
     * app. The handle is opened {@code O_PATH}, only to be passed on: as a
     * socket the system server would read the pipe too and take the app's
     * input events.
     */
    public static InputChannel fromHandle(String name, long handle, IBinder token)
            throws IOException {
        FileDescriptor fd = Broker.openHandle(handle, O_PATH);
        try {
            return fromFd(name, fd, token);
        } finally {
            try {
                android.system.Os.close(fd);
            } catch (android.system.ErrnoException e) {
                // The channel holds its own descriptor.
            }
        }
    }
}
