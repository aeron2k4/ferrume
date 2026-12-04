// Regenerate with javac --release 8 -g:none, then xxd -p the class file.
public class GreenMonitorWorker extends Thread {
    static Object LOCK;
    static GreenMonitorWorker shared;
    static int trace;
    static int stage;
    static int woke;
    static int errors;
    int role;

    // Keep allocation outside <clinit>, whose loader support is intentionally minimal.
    public static void init() {
        LOCK = new Object();
        shared = new GreenMonitorWorker();
    }

    public GreenMonitorWorker() {}
    public GreenMonitorWorker(int role) { this.role = role; }

    public void run() {
        try {
            switch (role) {
                case 1: waitForNotify(); break;
                case 2: notifyWaiter(); break;
                case 3: staticStep(); break;
                case 4: shared.instanceStep(); break;
                case 5: waitMany(); break;
                case 6: synchronized (LOCK) { LOCK.notify(); } break;
                case 7: synchronized (LOCK) { LOCK.notifyAll(); } break;
                case 8: wrongOwner(); break;
                case 9: fail(); break;
                case 10: checkClassMonitor(); break;
                default: synchronized (LOCK) { step(); }
            }
        } catch (InterruptedException e) {
            errors++;
        }
    }

    static void step() {
        trace = trace * 10 + 1;
        Thread.yield();
        trace = trace * 10 + 2;
    }

    static synchronized void staticStep() { step(); }
    synchronized void instanceStep() { step(); }

    static void waitForNotify() throws InterruptedException {
        synchronized (LOCK) {
            synchronized (LOCK) {
                stage = 1;
                while (stage < 2) { LOCK.wait(); }
                stage = 3;
            }
        }
    }

    static void notifyWaiter() {
        synchronized (LOCK) {
            LOCK.notify();
            Thread.yield();
            stage = 2;
        }
    }

    static void waitMany() throws InterruptedException {
        synchronized (LOCK) {
            stage++;
            LOCK.wait();
            woke++;
        }
    }

    static void wrongOwner() throws InterruptedException {
        try { LOCK.wait(); } catch (IllegalMonitorStateException e) { errors++; }
        try { LOCK.notify(); } catch (IllegalMonitorStateException e) { errors++; }
        try { LOCK.notifyAll(); } catch (IllegalMonitorStateException e) { errors++; }
    }

    static synchronized void fail() {
        Thread.yield();
        throw new RuntimeException("worker failed");
    }

    synchronized void checkClassMonitor() {
        // getClass() monitor must match the monitor of a static synchronized method.
        synchronized (getClass()) { step(); }
    }
}
