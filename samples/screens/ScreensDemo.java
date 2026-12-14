package sample;

import java.util.Date;
import javax.microedition.lcdui.*;
import javax.microedition.midlet.MIDlet;

public final class ScreensDemo extends MIDlet implements CommandListener {
    private Display display;
    private Form form;
    private TextField name;
    private ChoiceGroup color;
    private Gauge level;
    private DateField day;
    private List list;
    private TextBox editor;
    private Alert saved;
    private final Command next = new Command("Next", Command.SCREEN, 1);
    private final Command save = new Command("Save", Command.OK, 1);
    private final Command back = new Command("Back", Command.BACK, 2);

    public void startApp() {
        if (display != null) return;
        display = Display.getDisplay(this);
        form = new Form("Profile");
        name = new TextField("Name", "", 32, TextField.ANY);
        color = new ChoiceGroup("Color", Choice.EXCLUSIVE, new String[]{"Red", "Blue"}, null);
        level = new Gauge("Level", true, 10, 4);
        day = new DateField("Day", DateField.DATE);
        day.setDate(new Date(0L));
        form.append(name);
        form.append(color);
        form.append(level);
        form.append(day);
        form.addCommand(next);
        form.setCommandListener(this);
        list = new List("Pick a greeting", List.IMPLICIT);
        list.append("Hello", null);
        list.append("Welcome", null);
        list.addCommand(back);
        list.setCommandListener(this);
        editor = new TextBox("Edit greeting", "", 80, TextField.ANY);
        editor.addCommand(back);
        editor.addCommand(save);
        editor.setCommandListener(this);
        display.setCurrent(form);
    }

    public void commandAction(Command command, Displayable source) {
        if (source == form && command == next) {
            display.setCurrent(list);
        } else if (source == list && command == List.SELECT_COMMAND) {
            String greeting = list.getString(list.getSelectedIndex());
            editor.setString(new StringBuffer(greeting).append(" ").append(name.getString()).toString());
            display.setCurrent(editor);
        } else if (source == editor && command == save) {
            saved = new Alert("Saved", editor.getString(), null, AlertType.CONFIRMATION);
            saved.setTimeout(Alert.FOREVER);
            display.setCurrent(saved, form);
        } else if (command == back) {
            if (source == editor) display.setCurrent(list);
            else display.setCurrent(form);
        }
    }

    public void pauseApp() {}
    public void destroyApp(boolean unconditional) {}
}
