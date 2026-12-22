using System;
using System.Collections.Concurrent;
using System.Drawing;
using System.IO;
using System.Linq;
using System.Speech.AudioFormat;
using System.Speech.Synthesis;
using System.Text;
using System.Threading;
using System.Windows.Forms;
using Microsoft.Win32;

namespace NodeDeskVoice
{
    // The only free-form speech accepted is a single sentence in note mode.
    // No notes, titles, selected text or raw recognition results cross stdout.
    internal sealed class Conversation
    {
        private readonly Func<string, string> execute;
        private readonly Action<string> save;
        private bool paused;
        private string draft;
        internal bool Dictating { get; private set; }
        internal bool Stopped { get; private set; }
        internal string Phase
        {
            get { return Stopped ? "stopped" : paused ? "paused" : Dictating || draft != null ? "note" : "listening"; }
        }
        internal const string Wake = "computer ";
        internal static readonly string[] Phrases = Desktop.Commands.Concat(new[] {
            "help", "pause", "resume", "take a note", "save note", "stop listening"
        }).Select(x => Wake + x).Concat(new[] { "stop listening" }).ToArray();

        internal Conversation(Func<string, string> desktop, Action<string> write)
        {
            execute = desktop;
            save = write;
        }

        internal string Handle(string phrase)
        {
            if (Stopped || String.IsNullOrEmpty(phrase)) return null;
            if (phrase == "stop listening" || phrase == "computer stop listening")
            {
                Stopped = true;
                draft = null;
                Dictating = false;
                return null;
            }
            if (paused)
            {
                if (phrase != "computer resume") return null;
                paused = false;
                return "Listening again.";
            }
            if (phrase == "computer pause" || phrase == "computer cancel")
            {
                execute("cancel");
                Dictating = false;
                draft = null;
                paused = phrase == "computer pause";
                return paused ? "Paused. Say computer resume, or stop listening." : "Cancelled.";
            }
            if (Dictating)
            {
                Dictating = false;
                if (phrase.Length > 400) return "Too long. Please start a shorter note.";
                draft = phrase;
                return "I heard, " + draft + ". Say computer save note, or computer cancel.";
            }
            if (!Phrases.Contains(phrase)) return null;
            string cmd = phrase.Substring(Wake.Length);
            if (draft != null)
            {
                if (cmd != "save note") return "Say computer save note, or computer cancel.";
                try { save(draft); }
                catch (Exception) { return "Couldn't save in Documents. Try again, or say computer cancel."; }
                draft = null;
                return "Saved in Documents, NodeDesk Notes.";
            }
            if (cmd == "take a note")
            {
                execute("cancel");
                Dictating = true;
                return "Speak one sentence now.";
            }
            if (cmd == "help" || cmd == "resume" || cmd == "save note")
            {
                execute("cancel");
                if (cmd == "resume") return "Already listening.";
                if (cmd == "save note") return "No note yet. Say computer take a note.";
                return "Start with computer. Try list windows, switch one, where am I, list controls, read selection, open files, open browser, time, battery, volume up, or take a note. Say stop listening to turn off the microphone.";
            }
            return execute(cmd);
        }

        internal static void Save(string text)
        {
            string docs = Environment.GetFolderPath(Environment.SpecialFolder.MyDocuments);
            if (String.IsNullOrEmpty(docs) || !Path.IsPathRooted(docs)) throw new IOException();
            string dir = Directory.CreateDirectory(Path.Combine(docs, "NodeDesk Notes")).FullName;
            string file = DateTime.Now.ToString("yyyy-MM-dd HH-mm-ss") + "-" + Guid.NewGuid().ToString("N") + ".txt";
            using (var stream = new FileStream(Path.Combine(dir, file), FileMode.CreateNew, FileAccess.Write))
            using (var writer = new StreamWriter(stream, new UTF8Encoding(false))) writer.WriteLine(text);
        }
    }

    internal sealed class Indicator : Form
    {
        private readonly Label status = new Label();
        protected override bool ShowWithoutActivation { get { return true; } }
        protected override CreateParams CreateParams
        {
            get { var p = base.CreateParams; p.ExStyle |= 0x08000000 | 0x80; return p; }
        }
        internal Indicator()
        {
            FormBorderStyle = FormBorderStyle.None;
            ShowInTaskbar = false;
            TopMost = true;
            StartPosition = FormStartPosition.Manual;
            ClientSize = new Size(310, 44);
            Rectangle area = Screen.PrimaryScreen.WorkingArea;
            Location = new Point(area.Right - Width - 12, area.Bottom - Height - 12);
            BackColor = Color.FromArgb(24, 24, 27);
            ForeColor = Color.Aquamarine;
            status.SetBounds(12, 2, 215, 40);
            status.TextAlign = ContentAlignment.MiddleLeft;
            status.Text = "NodeDesk  |  Starting voice";
            Controls.Add(status);
            var stop = new Button { Text = "Stop mic", BackColor = Color.MistyRose, ForeColor = Color.Black };
            stop.SetBounds(228, 6, 76, 32);
            stop.Click += delegate { Voice.Stop(); };
            Controls.Add(stop);
            FormClosed += delegate { Voice.Stop(); };
        }
        internal void UpdatePhase(string phase)
        {
            BeginInvoke((Action)delegate {
                status.Text = "NodeDesk  |  " + (phase == "paused" ? "Paused (mic on)" :
                    phase == "note" ? "Voice note" : "Listening");
            });
        }
    }

    internal static class Voice
    {
        private static readonly BlockingCollection<byte[]> Frames = new BlockingCollection<byte[]>(20);
        private static volatile bool gated = true;
        private static Indicator indicator;
        internal static void Stop()
        {
            Console.WriteLine("stopped");
            Environment.Exit(0);
        }

        private static void ReadAudio()
        {
            try
            {
                using (var input = Console.OpenStandardInput())
                    for (;;)
                    {
                        byte[] frame = new byte[640];
                        bool skip = gated;
                        int offset = 0;
                        while (offset < frame.Length)
                        {
                            int n = input.Read(frame, offset, frame.Length - offset);
                            if (n == 0) { Environment.Exit(0); return; }
                            offset += n;
                        }
                        // Drop audio while the assistant speaks, including queued echoes.
                        if (!skip && !gated && !Frames.TryAdd(frame)) Environment.Exit(2);
                    }
            }
            catch (Exception) { Environment.Exit(2); }
        }

        private static void Respond(Conversation state, Engine engine, SpeechSynthesizer speech, string reply)
        {
            gated = true;
            indicator.UpdatePhase(state.Phase);
            Console.WriteLine(state.Phase);
            speech.Speak(reply);
            Thread.Sleep(180);
            byte[] unused;
            while (Frames.TryTake(out unused)) { }
            engine.Reset(state.Dictating);
            gated = false;
        }

        private static void Listen()
        {
            var ready = new ManualResetEventSlim();
            var display = new Thread(() => {
                indicator = new Indicator();
                indicator.Shown += delegate { ready.Set(); };
                SystemEvents.SessionSwitch += (sender, e) => {
                    if (e.Reason == SessionSwitchReason.SessionLock || e.Reason == SessionSwitchReason.SessionLogoff ||
                        e.Reason == SessionSwitchReason.RemoteDisconnect || e.Reason == SessionSwitchReason.ConsoleDisconnect) Stop();
                };
                Application.Run(indicator);
            }) { IsBackground = true };
            display.SetApartmentState(ApartmentState.STA);
            display.Start();
            new Thread(ReadAudio) { IsBackground = true }.Start();
            if (!ready.Wait(5000)) throw new TimeoutException();
            var state = new Conversation(new Desktop().Execute, Conversation.Save);
            using (var engine = new Engine(Conversation.Phrases))
            using (var speech = new SpeechSynthesizer())
            {
                speech.SetOutputToDefaultAudioDevice();
                Respond(state, engine, speech, "Listening. Say computer help.");
                int samples = 0;
                for (;;)
                {
                    string phrase = engine.Feed(Frames.Take());
                    // Bound continuous audio, including background noise in dictation.
                    if (++samples >= 1000 && phrase == null) phrase = engine.Finish();
                    if (phrase == null) continue;
                    samples = 0;
                    gated = true;
                    string reply = state.Handle(phrase);
                    if (state.Stopped) Stop();
                    if (reply != null) Respond(state, engine, speech, reply);
                    else
                    {
                        engine.Reset(state.Dictating);
                        gated = false;
                    }
                }
            }
        }

        private static void Check(bool condition)
        {
            if (!condition) throw new InvalidOperationException("Voice state self-test failed.");
        }

        private static string Recognize(Engine engine, SpeechSynthesizer speech, string words)
        {
            using (var audio = new MemoryStream())
            {
                var format = new SpeechAudioFormatInfo(16000, AudioBitsPerSample.Sixteen, AudioChannel.Mono);
                speech.SetOutputToAudioStream(audio, format);
                speech.Speak(words);
                speech.SetOutputToNull();
                byte[] bytes = audio.ToArray();
                for (int i = 0; i < bytes.Length + 32000; i += 640)
                {
                    var frame = new byte[640];
                    if (i < bytes.Length) Array.Copy(bytes, i, frame, 0, Math.Min(640, bytes.Length - i));
                    string result = engine.Feed(frame);
                    if (!String.IsNullOrEmpty(result)) return result;
                }
                return engine.Finish();
            }
        }

        private static void Test()
        {
            Engine.SelfTest();
            Desktop.SelfTest();
            string action = null, saved = null;
            var state = new Conversation(cmd => action = cmd, text => saved = text);
            state.Handle("open files");
            state.Handle("computer delete");
            Check(action == null);
            state.Handle("computer pause");
            state.Handle("computer open files");
            Check(action == "cancel" && state.Phase == "paused");
            state.Handle("computer resume");
            state.Handle("computer open files");
            Check(action == "open files" && state.Phase == "listening");
            state.Handle("computer take a note");
            state.Handle("computer open browser");
            Check(!state.Dictating && state.Phase == "note" && action == "cancel" && saved == null);
            state.Handle("computer cancel");
            state.Handle("computer save note");
            Check(saved == null);
            state.Handle("computer take a note");
            state.Handle("remember the milk");
            state.Handle("computer save note");
            Check(saved == "remember the milk" && state.Phase == "listening");
            state.Handle("computer take a note");
            state.Handle("stop listening");
            state.Handle("computer open files");
            Check(state.Stopped && action == "cancel");
            Console.WriteLine("Parser, navigation safety, pause, dictation, cancellation and stop tests passed.");
            using (var engine = new Engine(Conversation.Phrases))
            using (var speech = new SpeechSynthesizer())
            {
                engine.CheckWords();
                int hits = 0;
                foreach (var words in new[] { "computer help", "computer time", "computer list windows", "computer open files", "stop listening" })
                {
                    engine.Reset(false);
                    string heard = Recognize(engine, speech, words);
                    Console.WriteLine("Synthetic: {0} -> {1}", words, heard);
                    if (heard == words) hits++;
                    else if (words == "stop listening" || heard.Length > 0) throw new InvalidOperationException("Unexpected voice command.");
                }
                if (hits < 4) throw new InvalidOperationException("Too few commands recognized.");
                engine.Reset(true);
                string note = Recognize(engine, speech, "remember to buy some milk");
                Console.WriteLine("Synthetic note: {0}", note);
                Check(note.Length > 0);
            }
        }

        [MTAThread]
        private static int Main(string[] args)
        {
            bool test = args.Length == 1 && args[0] == "--self-test";
            try
            {
                if (test) Test();
                else if (args.Length == 1 && args[0] == "--listen" && Console.IsInputRedirected && Console.IsOutputRedirected) Listen();
                else return 2;
                return 0;
            }
            catch (Exception ex)
            {
                if (test) Console.Error.WriteLine(ex);
                else Console.WriteLine("error");
                return 1;
            }
        }
    }
}
