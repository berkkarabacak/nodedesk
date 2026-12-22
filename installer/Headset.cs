using System;
using System.Diagnostics;
using System.IO;
using System.Drawing;
using System.Speech.Synthesis;
using System.Speech.AudioFormat;
using System.Threading;
using System.Windows.Forms;

public class Harness {
    static Process helper;
    static SpeechSynthesizer voice;
    static ManualResetEvent ready = new ManualResetEvent(false);
    static ManualResetEvent clicked = new ManualResetEvent(false);
    static Form window;
    static void WaitFor(string expected) {
        var line = helper.StandardOutput.ReadLineAsync();
        if (!line.Wait(12000) || line.Result != expected) throw new Exception("Expected " + expected + ", got " + (line.IsCompleted ? line.Result : "timeout"));
        Console.WriteLine("Received " + line.Result);
        Thread.Sleep(650);
    }
    static void Say(string words, string expected) {
        using (var memory = new MemoryStream()) {
            voice.SetOutputToAudioStream(memory, new SpeechAudioFormatInfo(16000, AudioBitsPerSample.Sixteen, AudioChannel.Mono));
            voice.Speak(words);
            voice.SetOutputToNull();
            byte[] bytes = memory.ToArray();
            Console.WriteLine("Saying " + words + " len " + bytes.Length + "  probe " + BitConverter.ToString(bytes,12800,16));
            for (int i=-19200; i<bytes.Length+112000; i+=640) {
                var frame = new byte[640];
                if (i>=0 && i<bytes.Length) Array.Copy(bytes,i,frame,0,Math.Min(640,bytes.Length-i));
                try { helper.StandardInput.BaseStream.Write(frame,0,frame.Length); }
                catch (IOException) { if (expected=="stopped") break; throw; }
                Thread.Sleep(12);
            }
        }
        WaitFor(expected);
    }
    [MTAThread] static void Main() {
        var ui = new Thread(() => {
            window = new Form { Text="NodeDesk QA fixture", ClientSize=new Size(480,300) };
            var b = new Button { Text="Home", Left=45, Top=70, Width=120 };
            b.Click += delegate { clicked.Set(); };
            window.Controls.Add(b);
            window.Controls.Add(new Button { Text="Delete", Left=50, Top=180, Width=110 });
            window.Shown += delegate { window.Activate(); ready.Set(); };
            Application.Run(window);
        }) { IsBackground = true };
        ui.SetApartmentState(ApartmentState.STA);
        ui.Start();
        if(!ready.WaitOne(5000)) throw new TimeoutException();
        Console.InputEncoding = new System.Text.UTF8Encoding(false);
        voice = new SpeechSynthesizer();
        helper = Process.Start(new ProcessStartInfo(Path.GetFullPath("NodeDesk.Voice.exe"), "--listen") {
            UseShellExecute=false, RedirectStandardInput=true, RedirectStandardOutput=true, CreateNoWindow=true });
        try {
            WaitFor("listening");
            Say("computer pause","paused");
            Say("computer resume","listening");
            Say("computer take a note","note");
            Say("remember to buy some milk","note");
            Say("computer cancel","listening");
            window.Invoke((Action)(() => window.Activate()));
            Say("computer list controls","listening");
            Say("computer choose one","listening");
            if(clicked.WaitOne(0)) throw new Exception("Acted before confirmation");
            Say("computer confirm","listening");
            bool ok = clicked.WaitOne(1500);
            Say("stop listening","stopped");
            if(!helper.WaitForExit(3000) || helper.ExitCode!=0) throw new Exception("Failed to stop");
            if(!ok) throw new Exception("Fixture Home button did not receive an invocation");
            Console.WriteLine("The live pipe, desktop navigation with confirmation, note cancel and spoken stop succeeded.");
        } finally {
            if(!helper.HasExited) helper.Kill();
        }
    }
}