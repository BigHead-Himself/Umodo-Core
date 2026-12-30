package app.umodo.tests;

import android.app.Instrumentation;
import android.os.Bundle;
import android.os.Environment;
import java.io.BufferedReader;
import java.io.File;
import java.io.InputStreamReader;

/**
 * Runs a program of the APK as the app: adb shell am instrument -w -e run live -e at shared app.umodo.tests/.Run
 * run: the program (lib<run>.so in the APK), args: what it is given, at: where it may work ("own": the app's own folder,
 * "shared": the shared storage, "outer": the app's folder on the shared storage), env: more settings, "A=1 B=2".
 */
public class Run extends Instrumentation {
    private Bundle ask;

    @Override
    public void onCreate(Bundle ask) {
        this.ask = ask;
        start();
    }

    @Override
    public void onStart() {
        String said = "";
        int code = -1;
        try {
            File own = new File(getTargetContext().getFilesDir(), "work");
            String at = ask.getString("at", "own");
            File place = at.equals("shared") ? new File(Environment.getExternalStorageDirectory(), ".umodo-tests")
                    : at.equals("outer") ? new File(getTargetContext().getExternalFilesDir(null), "work") : own;
            place.mkdirs();
            own.mkdirs();
            String lib = getTargetContext().getApplicationInfo().nativeLibraryDir + "/lib" + ask.getString("run") + ".so";
            String args = ask.getString("args", "");
            ProcessBuilder p = new ProcessBuilder(args.isEmpty() ? new String[] {lib} : (lib + " " + args).split(" "));
            p.environment().put("LIVE_DIR", place.getPath());
            p.environment().put("TMPDIR", own.getPath());
            p.environment().put("HOME", own.getPath());
            for (String e : ask.getString("env", "").split(" ")) {
                if (e.contains("=")) p.environment().put(e.substring(0, e.indexOf('=')), e.substring(e.indexOf('=') + 1));
            }
            Process run = p.directory(own).redirectErrorStream(true).start();
            BufferedReader r = new BufferedReader(new InputStreamReader(run.getInputStream(), "UTF-8"));
            StringBuilder b = new StringBuilder();
            for (String l; (l = r.readLine()) != null; ) b.append(l).append('\n');
            code = run.waitFor();
            // Only an empty folder goes.
            place.delete();
            said = b.toString();
        } catch (Exception e) {
            said = e.toString();
        }
        Bundle out = new Bundle();
        out.putString("said", "\n" + said);
        out.putString("ended", String.valueOf(code));
        finish(code == 0 ? -1 : 0, out);
    }
}
