package org.andruna.reset;

import android.app.job.JobParameters;
import android.app.job.JobService;
import android.util.Log;

/** The job's service; the test drops the job before it is due. */
public class Work extends JobService {
    @Override
    public boolean onStartJob(JobParameters params) {
        Log.w("ResetTest", "reset: job ran");
        return false;
    }

    @Override
    public boolean onStopJob(JobParameters params) {
        return false;
    }
}
