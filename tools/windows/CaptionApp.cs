using System;
using System.Diagnostics;
using System.IO;
using System.Reflection;
using System.Security.Cryptography;
using System.Windows.Forms;

[assembly: AssemblyTitle("视频转笔记 · 字幕版")]
[assembly: AssemblyVersion("1.0.0.0")]
[assembly: AssemblyCopyright("Copyright (c) 2026 mizorewww and contributors")]

internal static class CaptionApp {
    [STAThread]
    static int Main(string[] args) {
        try {
            // A versioned, local HTML file keeps browser downloads and file picking
            // available without a server, network permission or administrator rights.
            var dir = Path.Combine(Environment.GetFolderPath(
                Environment.SpecialFolder.LocalApplicationData), "Course2MD", "Captions");
            Directory.CreateDirectory(dir);
            byte[] page;
            using (var buffer = new MemoryStream())
            using (var resource = Assembly.GetExecutingAssembly().GetManifestResourceStream("page")) {
                resource.CopyTo(buffer);
                page = buffer.ToArray();
            }
            string name;
            using (var sha = SHA256.Create())
                name = BitConverter.ToString(sha.ComputeHash(page)).Replace("-", "");
            string dest = Path.Combine(dir, name + ".html");
            string tmp = Path.Combine(dir, Guid.NewGuid().ToString("N") + ".tmp");
            try {
                using (var stream = new FileStream(tmp, FileMode.CreateNew, FileAccess.Write, FileShare.None))
                    stream.Write(page, 0, page.Length);
                if (File.Exists(dest)) File.Replace(tmp, dest, null);
                else {
                    try { File.Move(tmp, dest); }
                    catch (IOException) {
                        if (!File.Exists(dest)) throw;
                        File.Replace(tmp, dest, null);
                    }
                }
            } finally {
                if (File.Exists(tmp)) File.Delete(tmp);
            }
            if (args.Length == 1 && args[0] == "--extract-only") return 0;
            Process.Start(new ProcessStartInfo(dest) { UseShellExecute = true, Verb = "open" });
            return 0;
        } catch (Exception e) {
            if (args.Length == 0) MessageBox.Show("请下载独立 HTML 文件，用 Edge 或 Chrome 打开。\n" + e.Message,
                "视频转笔记 · 字幕版", MessageBoxButtons.OK, MessageBoxIcon.Warning);
            return 1;
        }
    }
}
