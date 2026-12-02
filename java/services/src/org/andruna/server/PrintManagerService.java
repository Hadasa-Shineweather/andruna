package org.andruna.server;

import android.os.Bundle;
import android.os.Parcel;
import android.os.RemoteException;
import android.print.IPrintDocumentAdapter;
import android.print.IPrintJobStateChangeListener;
import android.print.IPrintManager;
import android.print.IPrintServicesChangeListener;
import android.print.PrintAttributes;
import android.print.PrintJobId;
import android.print.PrintJobInfo;
import android.printservice.PrintServiceInfo;
import android.printservice.recommendation.RecommendationInfo;

import org.andruna.server.gen.UnsupportedIPrintManager;

import java.util.List;

/**
 * {@code print} (ADR 0139): Android's print manager with no print service
 * installed. There are no print jobs and no print services; listeners are
 * accepted. A print request ({@code PrintManager.print}) needs the print
 * spooler's activity, which a device without print services does not have:
 * it returns no result, so the app's print call ends with no job (Android
 * answers the same way when printing is disabled). Printing through
 * Windows is later work.
 *
 * <p>Implemented: getPrintJobInfos, getPrintJobInfo, getPrintServices,
 * getPrintServiceRecommendations, print, and the listener registrations.
 * Other methods: Android's unsupported path.
 */
public final class PrintManagerService extends UnsupportedIPrintManager {
    public static final String NAME = "print";

    private final Coverage mCoverage;

    public PrintManagerService() {
        mCoverage = new Coverage(NAME, getClass(), IPrintManager.Stub.class);
    }

    @Override
    public boolean onTransact(int code, Parcel data, Parcel reply, int flags)
            throws RemoteException {
        if (mCoverage.unsupported(code)) {
            return false;
        }
        return super.onTransact(code, data, reply, flags);
    }

    @Override
    public List<PrintJobInfo> getPrintJobInfos(int appId, int userId) {
        return List.of();
    }

    @Override
    public PrintJobInfo getPrintJobInfo(PrintJobId printJobId, int appId, int userId) {
        return null;
    }

    @Override
    public List<PrintServiceInfo> getPrintServices(int selectionFlags, int userId) {
        return List.of();
    }

    @Override
    public List<RecommendationInfo> getPrintServiceRecommendations(int userId) {
        return List.of();
    }

    @Override
    public Bundle print(String printJobName, IPrintDocumentAdapter printAdapter,
            PrintAttributes attributes, String packageName, int appId, int userId) {
        return null;
    }

    @Override
    public void addPrintJobStateChangeListener(IPrintJobStateChangeListener listener, int appId,
            int userId) {
    }

    @Override
    public void removePrintJobStateChangeListener(IPrintJobStateChangeListener listener,
            int userId) {
    }

    @Override
    public void addPrintServicesChangeListener(IPrintServicesChangeListener listener,
            int userId) {
    }

    @Override
    public void removePrintServicesChangeListener(IPrintServicesChangeListener listener,
            int userId) {
    }
}
