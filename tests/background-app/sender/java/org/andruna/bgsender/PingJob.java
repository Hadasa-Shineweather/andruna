package org.andruna.bgsender;

import android.app.job.JobParameters;
import android.app.job.JobService;

/** The sender's job: it runs after the sender's process has ended. */
public class PingJob extends JobService {
    @Override
    public boolean onStartJob(JobParameters params) {
        MainActivity.report("job ran " + params.getJobId());
        return false;
    }

    @Override
    public boolean onStopJob(JobParameters params) {
        return false;
    }
}
