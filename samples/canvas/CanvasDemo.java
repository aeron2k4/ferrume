package sample;

import java.io.IOException;
import javax.microedition.midlet.MIDlet;
import javax.microedition.lcdui.Canvas;
import javax.microedition.lcdui.Display;
import javax.microedition.lcdui.Font;
import javax.microedition.lcdui.Graphics;
import javax.microedition.lcdui.Image;

/** Small, original MIDP 2.0 sample; no Game API or high-level widgets. */
public final class CanvasDemo extends MIDlet {
    public DemoCanvas canvas;

    public void startApp() {
        if (canvas == null) {
            try {
                canvas = new DemoCanvas();
            } catch (IOException error) {
                throw new RuntimeException("Cannot load sample badge.png");
            }
        }
        Display display = Display.getDisplay(this);
        display.setCurrent(canvas);
        display.callSerially(canvas);
        System.out.println("CANVAS started");
    }

    public void pauseApp() {}
    public void destroyApp(boolean unconditional) {}

    public static final class DemoCanvas extends Canvas implements Runnable {
        private final Image badge;
        private final Image tile;
        private boolean clipOnly;
        public int paints;
        public int resizedWidth;
        public int resizedHeight;
        public int paintsAtResize;

        public int serialPaints;
        public int lastKey;
        public int repeats;
        public int releases;
        public int pointerEvents;
        public int markerX = 120;
        public int markerY = 200;

        DemoCanvas() throws IOException {
            setFullScreenMode(true);
            badge = Image.createImage("/badge.png");
            tile = Image.createImage(20, 20);
            Graphics graphics = tile.getGraphics();
            graphics.setColor(0x9944cc);
            graphics.fillRect(0, 0, 20, 20);
            graphics.setColor(0xffffff);
            graphics.drawLine(0, 0, 19, 19);
        }

        protected void sizeChanged(int width, int height) {
            resizedWidth = width;
            resizedHeight = height;
            paintsAtResize = paints;
        }

        protected void paint(Graphics graphics) {
            paints++;
            if (clipOnly) {
                // Try to expand beyond the system repaint clip.
                graphics.setClip(0, 0, getWidth(), getHeight());
                graphics.setColor(0xff44cc);
                graphics.fillRect(0, 0, getWidth(), getHeight());
                return;
            }
            graphics.setColor(0x101820);
            graphics.fillRect(0, 0, getWidth(), getHeight());
            graphics.setColor(0xffffff);
            graphics.setFont(Font.getFont(Font.FACE_MONOSPACE, Font.STYLE_BOLD, Font.SIZE_LARGE));
            graphics.drawString("FerruME", 12, 12, Graphics.TOP | Graphics.LEFT);
            graphics.setColor(0xee5544);
            graphics.fillRect(12, 48, 72, 32);
            graphics.setColor(0xffffff);
            graphics.drawRect(12, 48, 72, 32);
            graphics.setColor(0x33cc88);
            graphics.drawLine(12, 88, 84, 88);
            graphics.setColor(0x4488ee);
            graphics.fillArc(100, 48, 32, 32, 0, 360);
            graphics.drawImage(tile, 144, 64, Graphics.TOP | Graphics.LEFT);
            graphics.drawImage(badge, 184, 64, Graphics.TOP | Graphics.LEFT);
            graphics.setFont(Font.getDefaultFont());
            graphics.setColor(0xffcc33);
            graphics.drawString("Arrows / 2 4 6 8: move", 12, 120, Graphics.TOP | Graphics.LEFT);
            graphics.drawString("Click or drag: move", 12, 136, Graphics.TOP | Graphics.LEFT);
            graphics.drawString(new StringBuffer("Key: ").append(lastKey).toString(), 12, 152, Graphics.TOP | Graphics.LEFT);
            graphics.setColor(0xffffff);
            graphics.drawRect(12, 176, 215, 80);
            graphics.setColor(0xffcc33);
            graphics.fillRect(markerX - 3, markerY - 3, 7, 7);
            graphics.setColor(0xffffff);
            graphics.drawString("*: repaint only swatch", 12, 268, Graphics.TOP | Graphics.LEFT);
            graphics.setClip(16, 288, 48, 16);
            graphics.translate(8, 8);
            graphics.setColor(0x33cc88);
            graphics.fillRect(-100, -100, 10000, 10000);
        }

        protected void keyPressed(int key) {
            lastKey = key;
            if (key == KEY_STAR) {
                clipOnly = true;
                repaint(16, 288, 48, 16);
                serviceRepaints();
                clipOnly = false;
            } else {
                int action = getGameAction(key);
                if (action == LEFT) markerX -= 8;
                if (action == RIGHT) markerX += 8;
                if (action == UP) markerY -= 8;
                if (action == DOWN) markerY += 8;
                clampMarker();
                repaint(12, 120, 216, 160);
                serviceRepaints();
            }
            System.out.println(new StringBuffer("KEY ").append(key).toString());
        }

        protected void keyRepeated(int key) {
            repeats++;
            keyPressed(key);
        }

        protected void keyReleased(int key) {
            releases++;
        }

        protected void pointerPressed(int x, int y) { movePointer(x, y); }
        protected void pointerDragged(int x, int y) { movePointer(x, y); }
        protected void pointerReleased(int x, int y) { movePointer(x, y); }

        private void movePointer(int x, int y) {
            pointerEvents++;
            markerX = x;
            markerY = y;
            clampMarker();
            repaint(12, 176, 216, 81);
        }

        private void clampMarker() {
            if (markerX < 16) markerX = 16;
            if (markerX > 224) markerX = 224;
            if (markerY < 180) markerY = 180;
            if (markerY > 252) markerY = 252;
        }

        public void run() {
            serialPaints = paints;
            System.out.println("CANVAS painted");
        }
    }
}
