// Regenerate with javac --release 8 -g:none, then xxd -p the class file.
public class GreenClockWorker extends Thread {
    static Object LOCK;
    static int trace;
    static int stage;
    static int errors;
    long before;
    long after;
    long delay;
    int nanos;
    int role;
    int progress;

    public static void init() { LOCK = new Object(); }
    public GreenClockWorker(int role, long delay) { this.role = role; this.delay = delay; }

    public void run() {
        try {
            switch (role) {
                case 1:
                    synchronized (LOCK) {
                        before = System.currentTimeMillis();
                        stage = 1;
                        LOCK.wait(delay, nanos);
                        after = System.currentTimeMillis();
                        stage = 2;
                    }
                    break;
                case 2:
                    synchronized (LOCK) { LOCK.notifyAll(); stage = 3; }
                    break;
                case 3:
                    synchronized (LOCK) { sleepAndRecord(); }
                    break;
                case 4:
                    for (int i = 0; i < 10000; i++) { progress++; }
                    break;
                case 5:
                    stage = 1;
                    pauseInstance();
                    stage = 2;
                    break;
                case 6:
                    Thread child = new Thread(new GreenClockWorker(0, delay));
                    child.start();
                    stage = Thread.activeCount();
                    Thread.yield();
                    break;
                case 7:
                    // A Java callback from a native call must not drain its caller's frames.
                    if (!String.valueOf(this).equals("clock")) { errors++; }
                    progress = 37 + String.valueOf(this).length();
                    break;
                case 8:
                    GreenClockWorker local = new GreenClockWorker(0, 0);
                    local.progress = 42;
                    Thread.yield();
                    progress = local.progress;
                    break;
                case 9:
                    try {
                        String.valueOf(this);
                        errors++;
                    } catch (IllegalStateException e) { progress = 42; }
                    break;
                case 10:
                    progress = collectNative(new Object());
                    break;
                default:
                    sleepAndRecord();
            }
        } catch (InterruptedException e) { errors++; }
    }

    void sleepAndRecord() throws InterruptedException {
        before = System.currentTimeMillis();
        trace = trace * 10 + 1;
        Thread.sleep(delay);
        after = System.currentTimeMillis();
        trace = trace * 10 + 2;
    }

    public String toString() {
        if (role == 9) { throw new IllegalStateException("callback failed"); }
        Thread.yield();
        return "clock";
    }
    static native void pauseInstance();
    static native int collectNative(Object value);
}
