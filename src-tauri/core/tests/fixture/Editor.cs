// A small editor to test with: clips with their own contrast and exposure, a size, titles, and a slow, stubborn or moving
// interface when asked. Settings come as name=value, orders on standard input, and every change that really took effect is
// written to a log.
using System; using System.Collections.Generic; using System.Drawing; using System.IO; using System.Threading; using System.Windows.Forms;
public class Editor : Form {
  static Dictionary<string, string> set = new Dictionary<string, string> { {"a", "Contrast"}, {"b", "Exposure"}, {"contrast", "30"}, {"exposure", "12"}, {"delay", "0"}, {"kind", "slider"}, {"ignore", "0"}, {"log", ""}, {"title", "JARVIS test editor"}, {"top", "20"}, {"left", "20"}, {"drawn", "0"}, {"low", "-50"}, {"asks", "0"}, {"max", "0"}, {"busy", "0"} };
  [STAThread] public static void Main(string[] args) { foreach (var x in args) { int i = x.IndexOf('='); if (i > 0) set[x.Substring(0, i)] = x.Substring(i + 1); } Application.EnableVisualStyles(); Application.Run(new Editor()); }
  static int N(string k) { return int.Parse(set[k]); }
  int[][] clips; int clip; bool own; int ignore = N("ignore"); int drafts = 1;
  Control ca, cb; ListBox list; Label saved, count; Panel board; 
  static void Log(string s) { if (set["log"] != "") File.AppendAllText(set["log"], s + "\n"); }
  Control Make(string name, int y) {
    int x = N("left");
    if (set["kind"] == "slider") { var t = new TrackBar { AccessibleName = name, Minimum = N("low"), Maximum = 100, Location = new Point(x + 90, y), Width = 220, TickStyle = TickStyle.None, AutoSize = false, Height = 28 }; Controls.Add(t); Controls.Add(new Label { Text = name, Location = new Point(x, y + 4), Width = 85 }); return t; }
    if (set["kind"] == "number") { var u = new NumericUpDown { AccessibleName = name, Minimum = N("low"), Maximum = 100, Location = new Point(x + 90, y), Width = 80 }; Controls.Add(new Label { Text = name, Location = new Point(x, y + 4), Width = 85 }); Controls.Add(u); return u; }
    var b = new TextBox { Location = new Point(x + 90, y), Width = 80 }; Controls.Add(new Label { Text = name, Location = new Point(x, y + 4), Width = 85 }); Controls.Add(b); return b;
  }
  static int Get(Control c) { if (c is TrackBar) return ((TrackBar)c).Value; if (c is NumericUpDown) return (int)((NumericUpDown)c).Value; int n; return int.TryParse(c.Text, out n) ? n : 0; }
  void Put(Control c, int v) { own = true; if (c is TrackBar) ((TrackBar)c).Value = v; else if (c is NumericUpDown) ((NumericUpDown)c).Value = v; else c.Text = v.ToString(); own = false; }
  void Changed(Control c, int which) {
    if (own) return; int to = Get(c), at = clip; Log("asked " + to);
    if (ignore > 0) { ignore--; Put(c, clips[clip][which]); Log("ignored " + to); return; }
    Action land = () => { clips[at][which] = to; if (clip == at) Put(c, to); Log((which == 0 ? "a" : "b") + at + "=" + to); if (board != null) board.Invalidate(); };
    if (N("delay") == 0) { land(); return; }
    Put(c, clips[clip][which]);
    var t = new System.Windows.Forms.Timer { Interval = N("delay") }; t.Tick += (s, e) => { t.Stop(); land(); }; t.Start();
  }
  void Hook(Control c, int which) { if (c is TrackBar) ((TrackBar)c).ValueChanged += (s, e) => Changed(c, which); else if (c is NumericUpDown) ((NumericUpDown)c).ValueChanged += (s, e) => Changed(c, which); else c.TextChanged += (s, e) => Changed(c, which); }
  Editor() {
    Text = set["title"]; ClientSize = new Size(640, 460); StartPosition = FormStartPosition.CenterScreen;
    clips = new[] { new[] { N("contrast"), N("exposure") }, new[] { 55, -5 } };
    int y = N("top");
    if (set["drawn"] == "1") {
      board = new Panel { Location = new Point(N("left"), y), Size = new Size(330, 90), BackColor = Color.FromArgb(30, 30, 34) }; Controls.Add(board);
      board.Paint += (s, e) => { var f = new Font("Segoe UI", 11); e.Graphics.TextRenderingHint = System.Drawing.Text.TextRenderingHint.ClearTypeGridFit; string[] n = { set["a"], set["b"] }; for (int i = 0; i < 2; i++) { e.Graphics.DrawString(n[i], f, Brushes.Gainsboro, 12, 12 + i * 38); e.Graphics.DrawString(clips[clip][i].ToString(), f, Brushes.White, 240, 12 + i * 38); } };
      board.MouseDoubleClick += (s, e) => { if (e.X < 200) return; int w = e.Y < 45 ? 0 : 1; var box = new TextBox { Location = new Point(238, 10 + w * 38), Width = 60, Text = clips[clip][w].ToString() }; board.Controls.Add(box); box.Focus(); box.SelectAll(); box.KeyDown += (o, k) => { if (k.Control && k.KeyCode == Keys.A) { box.SelectAll(); k.SuppressKeyPress = true; } if (k.KeyCode == Keys.Enter) { k.SuppressKeyPress = true; int v; if (int.TryParse(box.Text, out v)) { clips[clip][w] = v; Log((w == 0 ? "a" : "b") + clip + "=" + v); } board.Controls.Remove(box); board.Invalidate(); } }; };
    } else { ca = Make(set["a"], y); cb = Make(set["b"], y + 40); Put(ca, clips[0][0]); Put(cb, clips[0][1]); Hook(ca, 0); Hook(cb, 1); }
    list = new ListBox { AccessibleName = "Clips", Location = new Point(400, 20), Size = new Size(200, 60) }; list.Items.Add("Clip 1"); list.Items.Add("Clip 2"); list.SelectedIndex = 0; Controls.Add(list);
    list.SelectedIndexChanged += (s, e) => { clip = Math.Max(0, list.SelectedIndex); if (ca != null) { Put(ca, clips[clip][0]); Put(cb, clips[clip][1]); } Log("clip " + clip); };
    int row = 150;
    foreach (var name in new[] { "Width", "Height", "Title 1", "Title 2", "Title 3" }) { var n = name; Controls.Add(new Label { Text = n, Location = new Point(20, row + 3), Width = 60 }); var t = new TextBox { AccessibleName = n, Location = new Point(90, row), Width = 300, Text = n == "Width" ? "1920" : n == "Height" ? "1080" : "" }; t.TextChanged += (s, e) => Log(n + "=" + t.Text); Controls.Add(t); row += 30; }
    count = new Label { Text = "Drafts: 1", Location = new Point(420, 150), Width = 180 }; Controls.Add(count);
    var dup = new Button { Text = "Duplicate", Location = new Point(420, 175), Width = 120 }; dup.Click += (s, e) => { drafts++; count.Text = "Drafts: " + drafts; Log("duplicate"); }; Controls.Add(dup);
    saved = new Label { Text = "Not applied yet", Location = new Point(420, 240), Width = 200 }; Controls.Add(saved);
    var apply = new Button { Text = "Apply", Location = new Point(420, 210), Width = 120 }; int skip = N("ignore"); apply.Click += (s, e) => { Log("apply"); if (set["asks"] == "1") { BeginInvoke((Action)Ask); return; } if (skip-- > 0) return; saved.Text = "Changes applied"; }; Controls.Add(apply);
    var loop = new CheckBox { Text = "Loop playback", Location = new Point(420, 270), Width = 180 }; loop.CheckedChanged += (s, e) => Log("loop=" + loop.Checked); Controls.Add(loop);
    if (set["max"] == "1") WindowState = FormWindowState.Maximized;
    if (set["busy"] == "1") { int step = 0; var t = new System.Windows.Forms.Timer { Interval = 50 }; t.Tick += (s, e) => { count.Text = "Drafts: " + step++; }; t.Start(); }
    Shown += (s, e) => Log("ready");
    new Thread(() => { string l; while ((l = Console.In.ReadLine()) != null) { var o = l.Split(' '); try { BeginInvoke((Action)(() => Order(o))); } catch { return; } } }) { IsBackground = true }.Start();
  }
  Form asking;
  void Ask() {
    asking = new Form { Text = "Unsaved changes", ClientSize = new Size(320, 120), StartPosition = FormStartPosition.CenterParent };
    asking.Controls.Add(new Label { Text = "Keep the changes to Clip 1?", Location = new Point(20, 20), Width = 280 });
    int x = 20; foreach (var name in new[] { "Keep changes", "Go back" }) { var n = name; var b = new Button { Text = n, Location = new Point(x, 70), Width = 120, DialogResult = DialogResult.OK }; b.Click += (s, e) => Log("answered " + n); asking.Controls.Add(b); x += 130; }
    asking.ShowDialog(this); asking = null; Log("dialog gone");
  }
  void Order(string[] o) {
    if (o[0] == "clip") list.SelectedIndex = int.Parse(o[1]);
    if (o[0] == "move") Location = new Point(int.Parse(o[1]), int.Parse(o[2]));
    if (o[0] == "shift" && ca != null) { ca.Left += int.Parse(o[1]); cb.Left += int.Parse(o[1]); }
    if (o[0] == "set") { clips[clip][0] = int.Parse(o[1]); if (ca != null) Put(ca, clips[clip][0]); }
    if (o[0] == "off") { ca.Enabled = false; }
    if (o[0] == "gone") { Controls.Remove(ca); }
    if (o[0] == "dialog") { var d = new Form { Text = "Unsaved changes", ClientSize = new Size(300, 120), StartPosition = FormStartPosition.CenterParent }; d.Controls.Add(new Label { Text = "Please wait for the export", Location = new Point(20, 20), Width = 250 }); d.Show(this); }
    if (o[0] == "modal") { Log("ordered " + string.Join(" ", o)); Ask(); return; }
    if (o[0] == "answer" && asking != null) asking.DialogResult = DialogResult.Cancel;
    if (o[0] == "hang") { Log("ordered " + string.Join(" ", o)); Thread.Sleep(int.Parse(o[1])); return; }
    if (o[0] == "front") Activate();
    Log("ordered " + string.Join(" ", o));
  }
}
