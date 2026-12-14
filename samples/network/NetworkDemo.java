package sample;

import java.io.InputStream;
import javax.microedition.io.Connector;
import javax.microedition.io.HttpConnection;
import javax.microedition.midlet.MIDlet;

/** The acceptance test substitutes the ephemeral port of its local HTTP server. */
public final class NetworkDemo extends MIDlet {
    public int result;

    public void startApp() {
        try {
            HttpConnection http = (HttpConnection) Connector.open(
                    "http://127.0.0.1:8080/demo", Connector.READ, true);
            if (http.getResponseCode() == HttpConnection.HTTP_OK) {
                InputStream stream = http.openInputStream();
                http.close();
                result = stream.read() * 256 + stream.read();
                if (stream.read() != -1) result = -3;
                stream.close();
            } else {
                http.close();
            }
        } catch (SecurityException denied) {
            result = -1;
        } catch (Exception failed) {
            result = -2;
        }
    }

    public void pauseApp() {}
    public void destroyApp(boolean unconditional) {}
}
