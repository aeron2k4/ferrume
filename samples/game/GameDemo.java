package sample;

import javax.microedition.midlet.MIDlet;
import javax.microedition.lcdui.*;
import javax.microedition.lcdui.game.*;
import javax.microedition.rms.*;

/** Cross the stepping stones to the green exit. Each move saves immediately. */
public final class GameDemo extends MIDlet {
    private Board board;

    public void startApp() {
        if (board == null) board = new Board();
        Display.getDisplay(this).setCurrent(board);
    }

    public void pauseApp() {}
    public void destroyApp(boolean unconditional) { board.save.closeRecordStore(); }

    public static final class Board extends GameCanvas implements RecordFilter, RecordComparator {
        final RecordStore save;
        final LayerManager scene = new LayerManager();
        final Sprite player;
        final TiledLayer ground;
        int x, y, slot;

        Board() {
            super(false);
            Image tiles = Image.createImage(60, 20);
            Graphics g = tiles.getGraphics();
            g.setColor(0x224466);
            g.fillRect(0, 0, 60, 20);
            g.setColor(0x45759a);
            g.fillRect(1, 1, 18, 18);
            g.setColor(0x33cc88);
            g.fillRect(21, 1, 18, 18);
            g.setColor(0xffcc33);
            g.fillRect(43, 3, 14, 14);
            ground = new TiledLayer(10, 10, tiles, 20, 20);
            ground.fillCells(0, 0, 10, 10, 1);
            for (int i = 2; i <= 8; i += 2) {
                ground.fillCells(i, 0, 1, 10, 0);
                ground.setCell(i, i % 4 == 2 ? 8 : 1, 1);
            }
            ground.setCell(9, 9, 2);
            player = new Sprite(tiles, 20, 20);
            player.setFrame(2);
            scene.append(player);
            scene.append(ground);
            scene.setViewWindow(0, 0, 200, 200);
            save = RecordStore.openRecordStore("stones", true);
            RecordEnumeration slots = save.enumerateRecords(this, this, false);
            if (slots.hasNextElement()) {
                slot = slots.nextRecordId();
                byte[] pos = save.getRecord(slot);
                x = pos[0];
                y = pos[1];
            }
            slots.destroy();
            draw();
        }

        public boolean matches(byte[] data) {
            return data != null && data.length == 2 && data[0] >= 0 && data[0] < 10
                && data[1] >= 0 && data[1] < 10 && ground.getCell(data[0], data[1]) != 0;
        }

        public int compare(byte[] a, byte[] b) {
            return a[0] > b[0] ? PRECEDES : a[0] == b[0] ? EQUIVALENT : FOLLOWS;
        }

        protected void keyRepeated(int key) { keyPressed(key); }
        protected void keyPressed(int key) {
            int nx = x, ny = y;
            int keys = getKeyStates();
            if ((keys & FIRE_PRESSED) != 0) { nx = 0; ny = 0; }
            else if ((keys & RIGHT_PRESSED) != 0) nx++;
            else if ((keys & LEFT_PRESSED) != 0) nx--;
            else if ((keys & DOWN_PRESSED) != 0) ny++;
            else if ((keys & UP_PRESSED) != 0) ny--;
            byte[] pos = { (byte)nx, (byte)ny };
            if (!matches(pos) || (x == nx && y == ny)) return;
            x = nx;
            y = ny;
            if (slot == 0) slot = save.addRecord(pos, 0, 2);
            else save.setRecord(slot, pos, 0, 2);
            draw();
            flushGraphics();
        }

        void draw() {
            Graphics g = getGraphics();
            g.setColor(0x101820);
            g.fillRect(0, 0, getWidth(), getHeight());
            player.setPosition(x * 20, y * 20);
            scene.paint(g, 20, 60);
            g.setColor(0xffffff);
            g.drawString(x == 9 && y == 9 ? "You made it!" : "Reach the green tile", 20, 24, 0);
            g.drawString("Arrows move   5 resets", 20, 276, 0);
        }
    }
}
