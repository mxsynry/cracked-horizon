package dev.horizon.distribution;

import android.content.Context;
import android.content.pm.PackageInfo;
import android.content.pm.PackageManager;
import android.content.pm.Signature;
import android.os.Build;

import java.io.File;
import java.util.Arrays;
import java.util.HashSet;
import java.util.Set;

/** Explains an installer rejection before the player is asked to install an update. */
public final class ApkUpdate {
    private ApkUpdate() {}

    @SuppressWarnings("deprecation")
    public static String problem(Context context, File apk) {
        PackageManager packages = context.getPackageManager();
        int flags = Build.VERSION.SDK_INT >= 28
                ? PackageManager.GET_SIGNING_CERTIFICATES : PackageManager.GET_SIGNATURES;
        try {
            String id = context.getPackageName();
            PackageInfo incoming = packages.getPackageArchiveInfo(apk.getAbsolutePath(), flags);
            if (incoming == null || !id.equals(incoming.packageName)) {
                return "This APK belongs to a different app. Download the update for this launcher.";
            }
            PackageInfo installed = packages.getPackageInfo(id, flags);
            if (!compatible(installed, incoming)) {
                return "This APK was signed with a different key. Keep this app installed and use Library to back up your worlds before moving to a build with another signing key.";
            }
            if (version(incoming) <= version(installed)) {
                return "This APK is already installed or older than your current build.";
            }
            return null;
        } catch (PackageManager.NameNotFoundException | RuntimeException error) {
            return "Android could not verify this update. Download the APK again.";
        }
    }

    @SuppressWarnings("deprecation")
    private static long version(PackageInfo app) {
        return Build.VERSION.SDK_INT >= 28 ? app.getLongVersionCode() : app.versionCode;
    }

    @SuppressWarnings("deprecation")
    private static boolean compatible(PackageInfo installed, PackageInfo incoming) {
        if (Build.VERSION.SDK_INT < 28) {
            Set<Signature> current = signatures(installed.signatures);
            return !current.isEmpty() && current.equals(signatures(incoming.signatures));
        }
        if (installed.signingInfo == null || incoming.signingInfo == null) return false;
        Set<Signature> current = signatures(installed.signingInfo.getApkContentsSigners());
        Set<Signature> next = signatures(incoming.signingInfo.getApkContentsSigners());
        if (current.isEmpty() || next.isEmpty()) return false;
        if (current.equals(next)) return true;
        return current.size() == 1 && next.size() == 1
                && signatures(incoming.signingInfo.getSigningCertificateHistory()).containsAll(current);
    }

    private static Set<Signature> signatures(Signature[] certs) {
        return certs == null ? new HashSet<>() : new HashSet<>(Arrays.asList(certs));
    }
}
