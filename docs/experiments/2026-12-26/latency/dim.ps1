# Windows PowerShell 5.1. Close either window with Alt+F4 to end the fixture.
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms
Add-Type -ReferencedAssemblies System.Drawing,System.Windows.Forms -TypeDefinition @'
using System;
using System.Drawing;
using System.Diagnostics;
using System.Runtime.InteropServices;
using System.Windows.Forms;

public sealed class DimFixture : Form {
    [DllImport("user32.dll")]
    static extern bool SetWindowPos(IntPtr h, IntPtr z, int x, int y, int w, int height, uint flags);
    static readonly Stopwatch Clock = Stopwatch.StartNew();
    readonly int slot;
    protected override bool ShowWithoutActivation { get { return true; } }

    public DimFixture(int index) {
        slot = index;
        Text = "R1 dim fixture " + slot;
        FormBorderStyle = FormBorderStyle.None;
        StartPosition = FormStartPosition.Manual;
        Bounds = new Rectangle(42 + 6*slot, 120 + 6*slot, 1000, 540);
        BackColor = Color.FromArgb(31, 32, 33);
        DoubleBuffered = true;
    }

    protected override void OnShown(EventArgs e) {
        base.OnShown(e);
        // HWND_BOTTOM, keep size and position, never activate.
        SetWindowPos(Handle, new IntPtr(1), 0, 0, 0, 0, 0x13);
    }

    protected override void WndProc(ref Message message) {
        base.WndProc(ref message);
        // WM_NCHITTEST: use the entire client area as a draggable title bar.
        if (message.Msg == 0x84 && message.Result == (IntPtr)1)
            message.Result = (IntPtr)2;
    }

    protected override void OnPaint(PaintEventArgs e) {
        double t = Clock.Elapsed.TotalSeconds;
        int x = 465 + (int)(220 * Math.Sin(t * (1 + slot * .23)));
        int y = 210 + (int)(66 * Math.Cos(t * (1.4 + slot * .13)));
        using (var brush = new SolidBrush(Color.FromArgb(85, 86, 87))) {
            e.Graphics.FillEllipse(brush, x, y, 14, 14);
        }
    }

    public static void Run() {
        using (var a = new DimFixture(0))
        using (var b = new DimFixture(1))
        using (var timer = new Timer()) {
            timer.Interval = 15;
            timer.Tick += delegate {
                if (a.IsDisposed || b.IsDisposed) {
                    Application.ExitThread();
                    return;
                }
                a.Invalidate();
                b.Invalidate();
            };
            a.Show();
            b.Show();
            timer.Start();
            Application.Run();
        }
    }
}
'@
[DimFixture]::Run()
