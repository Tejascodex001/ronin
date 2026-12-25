package local.ronin.faulty;

import android.app.*;
import android.content.Context;
import android.os.Bundle;
import android.text.InputType;
import android.view.*;
import android.widget.*;

/** A shop with faults put in on purpose. Each is named where it is; run.py checks that Ronin finds it. */
public class Main extends Activity {
    LinearLayout list; TextView total;
    <T extends View> T add(T v) { list.addView(v); return v; }
    Button button(String t, View.OnClickListener l) { Button b = add(new Button(this)); b.setText(t); b.setAllCaps(false); b.setOnClickListener(l); return b; }
    EditText box(String hint, int kind) { EditText e = add(new EditText(this)); e.setHint(hint); e.setInputType(kind); return e; }

    @Override public void onCreate(Bundle old) {
        super.onCreate(old);
        ScrollView s = new ScrollView(this); s.setFitsSystemWindows(true); list = new LinearLayout(this); list.setOrientation(LinearLayout.VERTICAL); list.setPadding(30, 30, 30, 30); s.addView(list); setContentView(s);
        // FAULT cut-off: the sentence does not fit on its one line.
        TextView note = add(new TextView(this)); note.setSingleLine(); note.setEllipsize(android.text.TextUtils.TruncateAt.END); note.setText("Orders placed before noon leave the same day, all others leave on the next working day.");
        total = add(new TextView(this)); total.setText("Total: 0");
        final EditText apples = box("Apples", InputType.TYPE_CLASS_NUMBER), pears = box("Pears", InputType.TYPE_CLASS_NUMBER);
        // FAULT wrong sum: it counts the pears once too often.
        button("Add up", v -> { int a = num(apples), p = num(pears); total.setText("Total: " + (a + p + (p > 0 ? 1 : 0))); });
        // FAULT crash: nobody picked an address.
        button("Order", v -> { try { send(null); } catch (RuntimeException e) { throw new IllegalStateException("could not send the order", e); } });
        // FAULT dead button.
        button("Use voucher", v -> { });
        // FAULT freeze: works on the screen's own thread.
        button("Refresh prices", v -> { android.os.SystemClock.sleep(9000); });
        // FAULT no name: a picture button that says nothing to a screen reader.
        ImageButton i = add(new ImageButton(this)); i.setImageResource(android.R.drawable.ic_menu_help); i.setOnClickListener(v -> total.setText("Total: help"));
        // These work, so nothing may be said about them.
        button("Say hello", v -> Toast.makeText(this, "Hello there", Toast.LENGTH_SHORT).show());
        button("Ask me", v -> new AlertDialog.Builder(this).setMessage("Empty the basket?").setPositiveButton("Yes, empty it", (d, w) -> total.setText("Total: 0, emptied")).setNegativeButton("No", null).show());
        Spinner c = add(new Spinner(this)); c.setContentDescription("Country"); c.setAdapter(new ArrayAdapter<>(this, android.R.layout.simple_spinner_dropdown_item, new String[]{"India", "Japan", "Peru"}));
        CheckBox g = add(new CheckBox(this)); g.setText("Gift wrap");
        EditText secret = box("Password", InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_PASSWORD); secret.setId(1001);
        for (int n = 1; n <= 12; n++) { TextView t = add(new TextView(this)); t.setText("Shelf " + n); t.setPadding(0, 40, 0, 40); }
        // FAULT covered: the keyboard lies over this box, because the window does not make room.
        EditText last = box("Remarks", InputType.TYPE_CLASS_TEXT); last.setId(1002);
        button("Send remarks", v -> total.setText("Remarks: " + last.getText()));
    }
    static int num(EditText e) { try { return Integer.parseInt(e.getText().toString()); } catch (NumberFormatException x) { return 0; } }
    static void send(String address) { if (address.isEmpty()) throw new IllegalArgumentException("empty"); }
}
