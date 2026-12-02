package org.andruna.server;

import android.app.job.IJobCallback;
import android.app.job.IJobScheduler;
import android.app.job.IJobService;
import android.app.job.JobInfo;
import android.app.job.JobParameters;
import android.app.job.JobScheduler;
import android.app.job.JobWorkItem;
import android.content.ComponentName;
import android.content.Intent;
import android.content.pm.ParceledListSlice;
import android.content.pm.ServiceInfo;
import android.net.Network;
import android.os.Binder;
import android.os.Handler;
import android.os.HandlerThread;
import android.os.IBinder;
import android.os.Parcel;
import android.os.RemoteException;
import android.os.SystemClock;
import android.util.Slog;

import org.andruna.server.gen.UnsupportedIJobScheduler;

import java.util.ArrayDeque;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.Objects;

/**
 * {@code jobscheduler}: apps' jobs, run while the app's process runs
 * ({@link AppServices}: no process is started for a job yet) and their
 * constraints are met, as far as Andruna knows them:
 * <ul>
 * <li>a network constraint is met when Windows reports internet access at
 * the system server's start (sysd's network line, ADR 0095), an unmetered
 * one also when Windows says the connection is not metered;</li>
 * <li>charging, battery not low, storage not low and device idle are not
 * known yet, so a job that requires one of them waits (until its
 * deadline, when it has one);</li>
 * <li>minimum latency, deadlines, periodic jobs and back-off follow
 * JobInfo.</li>
 * </ul>
 * A job runs as JobServiceContext runs it: its JobService is bound in the
 * app's process, startJob gets JobParameters with a callback, jobFinished
 * ends it (rescheduled with back-off when asked), and a job that runs
 * longer than 10 minutes is stopped. Jobs are not persisted across system
 * server starts. See docs/plan/quality-debt.md.
 *
 * <p>Implemented: schedule, enqueue, cancel, cancelAll,
 * cancelAllInNamespace, getAllPendingJobsInNamespace, getPendingJob,
 * getPendingJobReason, getStartedJobs, canRunUserInitiatedJobs. Other
 * methods: Android's unsupported path.
 */
public final class JobSchedulerService extends UnsupportedIJobScheduler {
    public static final String NAME = "jobscheduler";
    private static final String TAG = "AndrunaJobScheduler";
    private static final long MAX_RUN_MS = 10 * 60 * 1000L;
    private static final String BIND_JOB_SERVICE = "android.permission.BIND_JOB_SERVICE";

    /** One scheduled job. */
    private final class Job {
        final String packageName;
        final int uid;
        final String namespace;
        final JobInfo info;
        final ArrayDeque<JobWorkItem> work = new ArrayDeque<>();
        long earliest;
        long deadline;
        int failures;
        Running running;

        Job(String packageName, int uid, String namespace, JobInfo info, long now) {
            this.packageName = packageName;
            this.uid = uid;
            this.namespace = namespace;
            this.info = info;
            if (info.isPeriodic()) {
                earliest = now + info.getIntervalMillis() - info.getFlexMillis();
                deadline = now + info.getIntervalMillis();
            } else {
                earliest = now + info.getMinLatencyMillis();
                deadline = info.hasLateConstraint() ? now + info.getMaxExecutionDelayMillis()
                        : Long.MAX_VALUE;
            }
        }

        boolean matches(String ns, int id) {
            return Objects.equals(namespace, ns) && info.getId() == id;
        }
    }

    /** A job while it runs: its binding and the callback it reports to. */
    private final class Running extends IJobCallback.Stub {
        final Job job;
        final AppServices.Binding binding;
        IJobService service;
        JobParameters params;
        final List<JobWorkItem> delivered = new ArrayList<>();

        Running(Job job, AppServices.Binding binding) {
            this.job = job;
            this.binding = binding;
        }

        private boolean mine(int jobId) {
            return Binder.getCallingUid() == job.uid && jobId == job.info.getId();
        }

        @Override
        public void acknowledgeStartMessage(int jobId, boolean ongoing) {
            if (mine(jobId) && !ongoing) {
                mHandler.post(() -> finish(this, false));
            }
        }

        @Override
        public void acknowledgeStopMessage(int jobId, boolean reschedule) {
            if (mine(jobId)) {
                mHandler.post(() -> finish(this, reschedule));
            }
        }

        @Override
        public JobWorkItem dequeueWork(int jobId) {
            if (!mine(jobId)) {
                return null;
            }
            synchronized (JobSchedulerService.this) {
                JobWorkItem w = job.work.poll();
                if (w != null) {
                    delivered.add(w);
                }
                return w;
            }
        }

        @Override
        public boolean completeWork(int jobId, int workId) {
            if (!mine(jobId)) {
                return false;
            }
            synchronized (JobSchedulerService.this) {
                return delivered.removeIf(w -> w.getWorkId() == workId);
            }
        }

        @Override
        public void jobFinished(int jobId, boolean reschedule) {
            if (mine(jobId)) {
                mHandler.post(() -> finish(this, reschedule));
            }
        }

        @Override
        public void acknowledgeGetTransferredDownloadBytesMessage(int jobId, int workId,
                long transferredBytes) {
        }

        @Override
        public void acknowledgeGetTransferredUploadBytesMessage(int jobId, int workId,
                long transferredBytes) {
        }

        @Override
        public void updateEstimatedNetworkBytes(int jobId, JobWorkItem item,
                long downloadBytes, long uploadBytes) {
        }

        @Override
        public void updateTransferredNetworkBytes(int jobId, JobWorkItem item,
                long transferredDownloadBytes, long transferredUploadBytes) {
        }

        @Override
        public void setNotification(int jobId, int notificationId,
                android.app.Notification notification, int jobEndNotificationPolicy) {
        }

        @Override
        public void handleAbandonedJob(int jobId) {
        }
    }

    private final Control mControl;
    private final Packages mPackages;
    private final AppServices mServices;
    private final Coverage mCoverage;
    private final Handler mHandler;
    private final List<Job> mJobs = new ArrayList<>();
    private int mWorkIds;

    public JobSchedulerService(Control control, Packages packages, AppServices services) {
        super(Permissions.Enforcer.INSTANCE);
        mControl = control;
        mPackages = packages;
        mServices = services;
        mCoverage = new Coverage(NAME, getClass(), IJobScheduler.Stub.class);
        HandlerThread t = new HandlerThread("andruna-jobs");
        t.start();
        mHandler = new Handler(t.getLooper());
        services.addAttachListener(p -> mHandler.post(this::evaluate));
    }

    public Coverage coverage() {
        return mCoverage;
    }

    @Override
    public boolean onTransact(int code, Parcel data, Parcel reply, int flags)
            throws RemoteException {
        if (mCoverage.unsupported(code)) {
            return false;
        }
        return super.onTransact(code, data, reply, flags);
    }

    /** The package of the calling uid (its first one). */
    private String callerPackage() {
        for (String name : mControl.packageNames()) {
            if (mPackages.uid(name) == Binder.getCallingUid()) {
                return name;
            }
        }
        throw new SecurityException("no package for uid " + Binder.getCallingUid());
    }

    private int add(String namespace, JobInfo job, JobWorkItem work) {
        String pkg = callerPackage();
        ComponentName service = job.getService();
        if (service == null || !pkg.equals(service.getPackageName())) {
            throw new IllegalArgumentException("the job's service is not in " + pkg);
        }
        ServiceInfo si = mPackages.serviceInfo(service, 0);
        if (si == null) {
            throw new IllegalArgumentException("no such service " + service);
        }
        if (!BIND_JOB_SERVICE.equals(si.permission)) {
            throw new IllegalArgumentException("Scheduled service " + service
                    + " does not require android.permission.BIND_JOB_SERVICE permission");
        }
        int uid = Binder.getCallingUid();
        synchronized (this) {
            Job existing = null;
            for (Job j : mJobs) {
                if (j.uid == uid && j.matches(namespace, job.getId())) {
                    existing = j;
                }
            }
            Job j;
            if (work != null && existing != null && existing.info.equals(job)) {
                // enqueue adds work to the same job.
                j = existing;
            } else {
                if (existing != null) {
                    // Scheduling a job again replaces it; a running one is stopped.
                    mJobs.remove(existing);
                    Running r = existing.running;
                    if (r != null) {
                        mHandler.post(() -> stop(r, JobParameters.STOP_REASON_CANCELLED_BY_APP));
                    }
                }
                j = new Job(pkg, uid, namespace, job, SystemClock.elapsedRealtime());
                mJobs.add(j);
            }
            if (work != null) {
                work.setWorkId(++mWorkIds);
                j.work.add(work);
            }
        }
        mHandler.post(this::evaluate);
        return JobScheduler.RESULT_SUCCESS;
    }

    @Override
    public int schedule(String namespace, JobInfo job) {
        return add(namespace, job, null);
    }

    @Override
    public int enqueue(String namespace, JobInfo job, JobWorkItem work) {
        return add(namespace, job, work);
    }

    @Override
    public void cancel(String namespace, int jobId) {
        int uid = Binder.getCallingUid();
        cancelWhere(j -> j.uid == uid && j.matches(namespace, jobId));
    }

    @Override
    public void cancelAll() {
        int uid = Binder.getCallingUid();
        cancelWhere(j -> j.uid == uid);
    }

    @Override
    public void cancelAllInNamespace(String namespace) {
        int uid = Binder.getCallingUid();
        cancelWhere(j -> j.uid == uid && Objects.equals(j.namespace, namespace));
    }

    /** {@code package-reset}: the package's jobs are cancelled. */
    public java.util.Map<String, Integer> forgetPackage(String packageName) {
        return java.util.Map.of("jobs", cancelWhere(j -> j.packageName.equals(packageName)));
    }

    /** Cancels the jobs that match; their number. */
    private int cancelWhere(java.util.function.Predicate<Job> which) {
        List<Running> stop = new ArrayList<>();
        int n = 0;
        synchronized (this) {
            for (Job j : new ArrayList<>(mJobs)) {
                if (which.test(j)) {
                    mJobs.remove(j);
                    n++;
                    if (j.running != null) {
                        stop.add(j.running);
                    }
                }
            }
        }
        for (Running r : stop) {
            mHandler.post(() -> stop(r, JobParameters.STOP_REASON_CANCELLED_BY_APP));
        }
        return n;
    }

    @Override
    public synchronized ParceledListSlice<JobInfo> getAllPendingJobsInNamespace(
            String namespace) {
        int uid = Binder.getCallingUid();
        List<JobInfo> out = new ArrayList<>();
        for (Job j : mJobs) {
            if (j.uid == uid && Objects.equals(j.namespace, namespace)) {
                out.add(j.info);
            }
        }
        return new ParceledListSlice<>(out);
    }

    @Override
    public synchronized JobInfo getPendingJob(String namespace, int jobId) {
        int uid = Binder.getCallingUid();
        for (Job j : mJobs) {
            if (j.uid == uid && j.matches(namespace, jobId)) {
                return j.info;
            }
        }
        return null;
    }

    @Override
    public synchronized int getPendingJobReason(String namespace, int jobId) {
        int uid = Binder.getCallingUid();
        for (Job j : mJobs) {
            if (j.uid == uid && j.matches(namespace, jobId)) {
                if (j.running != null) {
                    return JobScheduler.PENDING_JOB_REASON_EXECUTING;
                }
                String why = unmet(j, SystemClock.elapsedRealtime());
                if (why == null) {
                    return JobScheduler.PENDING_JOB_REASON_UNDEFINED;
                }
                switch (why) {
                    case "latency":
                        return JobScheduler.PENDING_JOB_REASON_CONSTRAINT_MINIMUM_LATENCY;
                    case "network":
                        return JobScheduler.PENDING_JOB_REASON_CONSTRAINT_CONNECTIVITY;
                    case "charging":
                        return JobScheduler.PENDING_JOB_REASON_CONSTRAINT_CHARGING;
                    case "battery":
                        return JobScheduler.PENDING_JOB_REASON_CONSTRAINT_BATTERY_NOT_LOW;
                    case "storage":
                        return JobScheduler.PENDING_JOB_REASON_CONSTRAINT_STORAGE_NOT_LOW;
                    case "idle":
                        return JobScheduler.PENDING_JOB_REASON_CONSTRAINT_DEVICE_IDLE;
                    case "process":
                        return JobScheduler.PENDING_JOB_REASON_APP;
                    default:
                        return JobScheduler.PENDING_JOB_REASON_UNDEFINED;
                }
            }
        }
        return JobScheduler.PENDING_JOB_REASON_INVALID_JOB_ID;
    }

    @Override
    public synchronized List<JobInfo> getStartedJobs() {
        int uid = Binder.getCallingUid();
        List<JobInfo> out = new ArrayList<>();
        for (Job j : mJobs) {
            if (j.uid == uid && j.running != null) {
                out.add(j.info);
            }
        }
        return out;
    }

    @Override
    public boolean canRunUserInitiatedJobs(String packageName) {
        // User-initiated jobs need a notification the user sees; not yet.
        return false;
    }

    /** Why {@code j} cannot run now, or null. */
    private String unmet(Job j, long now) {
        if (now < j.earliest) {
            return "latency";
        }
        if (mServices.process(j.packageName) == null) {
            return "process";
        }
        if (now >= j.deadline) {
            // An expired deadline runs the job without its constraints.
            return null;
        }
        JobInfo i = j.info;
        if (i.getRequiredNetwork() != null || i.getNetworkType() != JobInfo.NETWORK_TYPE_NONE) {
            Control.NetworkSpec n = mControl.network();
            if (n == null || !n.level.equals("internet")) {
                return "network";
            }
            if (i.getNetworkType() == JobInfo.NETWORK_TYPE_UNMETERED && n.metered) {
                return "network";
            }
            if (i.getNetworkType() == JobInfo.NETWORK_TYPE_NOT_ROAMING && n.roaming) {
                return "network";
            }
        }
        // Not known yet (power and storage state are not reported to the
        // system server): such a job waits.
        if (i.isRequireCharging()) {
            return "charging";
        }
        if (i.isRequireBatteryNotLow()) {
            return "battery";
        }
        if (i.isRequireStorageNotLow()) {
            return "storage";
        }
        if (i.isRequireDeviceIdle()) {
            return "idle";
        }
        return null;
    }

    /** Starts the jobs that can run and plans the next look. */
    private void evaluate() {
        long now = SystemClock.elapsedRealtime();
        long next = Long.MAX_VALUE;
        List<Job> run = new ArrayList<>();
        synchronized (this) {
            for (Job j : mJobs) {
                if (j.running != null) {
                    continue;
                }
                String why = unmet(j, now);
                if (why == null) {
                    run.add(j);
                } else if (why.equals("latency")) {
                    next = Math.min(next, j.earliest);
                } else if (j.deadline != Long.MAX_VALUE) {
                    next = Math.min(next, j.deadline);
                }
            }
        }
        for (Job j : run) {
            start(j, now >= j.deadline);
        }
        mHandler.removeCallbacks(mEvaluate);
        if (next != Long.MAX_VALUE) {
            mHandler.postAtTime(mEvaluate, Math.max(next, now + 10));
        }
    }

    private final Runnable mEvaluate = this::evaluate;

    private void start(Job j, boolean deadlineExpired) {
        Intent intent = new Intent().setComponent(j.info.getService());
        final Running[] holder = new Running[1];
        try {
            AppServices.Binding b = mServices.bind(j.info.getService(), intent,
                    binder -> mHandler.post(() -> started(holder[0], binder, deadlineExpired)));
            if (b == null) {
                return;
            }
            Running r = new Running(j, b);
            holder[0] = r;
            synchronized (this) {
                j.running = r;
            }
            mHandler.postDelayed(() -> {
                if (j.running == r) {
                    stop(r, JobParameters.STOP_REASON_TIMEOUT);
                }
            }, MAX_RUN_MS);
        } catch (RemoteException e) {
            Slog.w(TAG, "cannot bind " + j.info.getService(), e);
        }
    }

    private void started(Running r, IBinder binder, boolean deadlineExpired) {
        if (r == null || r.job.running != r) {
            return;
        }
        if (binder == null) {
            Slog.w(TAG, r.job.info.getService() + " returned no binder");
            finish(r, false);
            return;
        }
        Control.NetworkSpec n = mControl.network();
        Network network = n != null && !n.level.equals("none")
                ? new Network(ConnectivityService.NET_ID) : null;
        r.service = IJobService.Stub.asInterface(binder);
        r.params = new JobParameters(r, r.job.namespace, r.job.info.getId(),
                r.job.info.getExtras(), r.job.info.getTransientExtras(),
                r.job.info.getClipData(), r.job.info.getClipGrantFlags(), deadlineExpired,
                false /* isExpedited */, false /* isUserInitiated */,
                null /* triggeredContentUris */, null /* triggeredContentAuthorities */,
                network);
        Slog.i(TAG, "starting job " + r.job.info.getId() + " of " + r.job.packageName);
        try {
            r.service.startJob(r.params);
        } catch (RemoteException e) {
            finish(r, false);
        }
    }

    private void stop(Running r, int reason) {
        if (r.service != null && r.params != null) {
            r.params.setStopReason(reason, JobParameters.INTERNAL_STOP_REASON_UNKNOWN,
                    "stopped by the job scheduler");
            try {
                r.service.stopJob(r.params);
                return;
            } catch (RemoteException e) {
                // Gone: finished below.
            }
        }
        finish(r, false);
    }

    /** The job ended: unbound; rescheduled, repeated (periodic) or removed. */
    private void finish(Running r, boolean reschedule) {
        Job j = r.job;
        synchronized (this) {
            if (j.running != r) {
                return;
            }
            j.running = null;
            // Work delivered but not completed goes back to the queue.
            for (int i = r.delivered.size() - 1; i >= 0; i--) {
                j.work.addFirst(r.delivered.get(i));
            }
            long now = SystemClock.elapsedRealtime();
            if (reschedule) {
                j.failures++;
                long backoff = j.info.getInitialBackoffMillis();
                long delay = j.info.getBackoffPolicy() == JobInfo.BACKOFF_POLICY_LINEAR
                        ? backoff * j.failures : backoff << Math.min(j.failures - 1, 20);
                j.earliest = now + Math.min(delay, 5 * 60 * 60 * 1000L);
            } else if (j.info.isPeriodic()) {
                j.failures = 0;
                j.earliest = now + j.info.getIntervalMillis() - j.info.getFlexMillis();
                j.deadline = now + j.info.getIntervalMillis();
            } else if (j.work.isEmpty()) {
                mJobs.remove(j);
            }
        }
        mServices.unbind(r.binding);
        mHandler.post(this::evaluate);
    }
}
