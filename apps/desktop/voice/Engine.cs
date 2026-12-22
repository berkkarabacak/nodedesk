// Local Vosk 0.3.45, 16 kHz mono signed PCM16. Owned by one recognition worker.
// Restrict native imports (including the Vosk runtime's dependencies) to the
// installed helper directory and Windows, regardless of the current directory.
using System;
using System.Collections;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Runtime.InteropServices;
using System.Text;
using System.Web.Script.Serialization;

[assembly: DefaultDllImportSearchPaths(DllImportSearchPath.ApplicationDirectory | DllImportSearchPath.System32)]

namespace NodeDeskVoice
{
    internal sealed class Engine : IDisposable
    {
        private const string Library = "libvosk.dll";
        private const CallingConvention C = CallingConvention.Cdecl;
        private const float Rate = 16000;
        private const int Limit = 65536;
        private static readonly UTF8Encoding Utf8 = new UTF8Encoding(false, true);

        [DllImport(Library, CallingConvention = C)]
        private static extern void vosk_set_log_level(int level);
        [DllImport(Library, CallingConvention = C)]
        private static extern IntPtr vosk_model_new([In] byte[] path);
        [DllImport(Library, CallingConvention = C)]
        private static extern void vosk_model_free(IntPtr model);
        [DllImport(Library, CallingConvention = C)]
        private static extern IntPtr vosk_recognizer_new(IntPtr model, float rate);
        [DllImport(Library, CallingConvention = C)]
        private static extern IntPtr vosk_recognizer_new_grm(IntPtr model, float rate, [In] byte[] json);
        [DllImport(Library, CallingConvention = C)]
        private static extern void vosk_recognizer_set_words(IntPtr recognizer, int enabled);
        [DllImport(Library, CallingConvention = C)]
        private static extern int vosk_recognizer_accept_waveform(IntPtr recognizer, [In] byte[] pcm, int bytes);
        [DllImport(Library, CallingConvention = C)]
        private static extern IntPtr vosk_recognizer_result(IntPtr recognizer);
        [DllImport(Library, CallingConvention = C)]
        private static extern IntPtr vosk_recognizer_final_result(IntPtr recognizer);
        [DllImport(Library, CallingConvention = C)]
        private static extern void vosk_recognizer_reset(IntPtr recognizer);
        [DllImport(Library, CallingConvention = C)]
        private static extern void vosk_recognizer_free(IntPtr recognizer);

        private IntPtr model, commands, notes;
        private bool dictating;
        private readonly HashSet<string> allowed = new HashSet<string>(StringComparer.Ordinal);

        internal Engine(IEnumerable<string> phrases)
        {
            foreach (string phrase in phrases)
                if (!String.IsNullOrWhiteSpace(phrase)) allowed.Add(phrase.Trim().ToLowerInvariant());
            if (allowed.Count == 0) throw new ArgumentException("Missing voice commands.");
            // A garbage token lets the decoder reject out-of-vocabulary noise.
            var grammar = new List<string>(allowed);
            grammar.Add("[unk]");
            string root = AppDomain.CurrentDomain.BaseDirectory;
            string folder = Path.Combine(root, "model");
            if (!File.Exists(Path.Combine(root, Library)) || !Directory.Exists(folder))
                throw new InvalidOperationException("The offline voice files are missing. Reinstall NodeDesk.");
            try
            {
                vosk_set_log_level(-1);
                // Some Windows builds use narrow fopen() internally. The
                // launcher sets its directory to the helper's own folder, so
                // prefer an ASCII path only after verifying the same location.
                string local = Path.GetFullPath("model");
                string path = String.Equals(local, folder, StringComparison.Ordinal) ? "model" : folder;
                model = vosk_model_new(Utf8.GetBytes(path + "\0"));
                if (model == IntPtr.Zero) throw new InvalidOperationException("Could not open the voice model.");
                string json = new JavaScriptSerializer().Serialize(grammar);
                commands = Prepare(vosk_recognizer_new_grm(model, Rate, Utf8.GetBytes(json + "\0")));
            }
            catch { Dispose(); throw; }
        }

        [DllImport(Library, CallingConvention = C)]
        private static extern int vosk_model_find_word(IntPtr model, [In] byte[] word);

        internal void CheckWords()
        {
            var missing = new HashSet<string>();
            foreach (string phrase in allowed)
                foreach (string word in phrase.Split(' '))
                    if (vosk_model_find_word(model, Utf8.GetBytes(word + "\0")) < 0) missing.Add(word);
            if (missing.Count > 0) throw new InvalidOperationException("Missing in model: " + String.Join(", ", missing));
        }

        private static IntPtr Prepare(IntPtr recognizer)
        {
            if (recognizer == IntPtr.Zero) throw new InvalidOperationException("Could not start voice recognition.");
            vosk_recognizer_set_words(recognizer, 1);
            return recognizer;
        }

        private IntPtr Active
        {
            get
            {
                if (model == IntPtr.Zero) throw new ObjectDisposedException("Engine");
                return dictating ? notes : commands;
            }
        }

        internal void Reset(bool dictation)
        {
            vosk_recognizer_reset(Active);
            if (dictation && notes == IntPtr.Zero) notes = Prepare(vosk_recognizer_new(model, Rate));
            dictating = dictation;
        }

        // Null means no utterance boundary yet. An empty result is a rejected turn.
        internal string Feed(byte[] pcm)
        {
            if (pcm == null || pcm.Length % 2 != 0) throw new ArgumentException("Expected PCM16 audio.");
            if (pcm.Length == 0) return null;
            int status = vosk_recognizer_accept_waveform(Active, pcm, pcm.Length);
            if (status < 0) throw new InvalidOperationException("Voice recognition failed.");
            return status == 1 ? Read(vosk_recognizer_result(Active)) : null;
        }

        internal string Finish()
        {
            return Read(vosk_recognizer_final_result(Active));
        }

        private string Read(IntPtr ptr)
        {
            if (ptr == IntPtr.Zero) return "";
            int count = 0;
            while (count < Limit && Marshal.ReadByte(ptr, count) != 0) count++;
            if (count == 0 || count == Limit) return "";
            byte[] buffer = new byte[count];
            Marshal.Copy(ptr, buffer, 0, count);
            try { return Parse(Utf8.GetString(buffer), dictating ? null : allowed); }
            catch (DecoderFallbackException) { return ""; }
        }

        // The grammar constrains recognition but can recombine words. Require
        // a complete allowed phrase, including its wake word, before dispatch.
        private static string Parse(string json, HashSet<string> vocabulary)
        {
            if (String.IsNullOrWhiteSpace(json) || json.Length > Limit) return "";
            object parsed;
            try
            {
                parsed = new JavaScriptSerializer { RecursionLimit = 8, MaxJsonLength = Limit }.DeserializeObject(json);
            }
            catch (ArgumentException) { return ""; }
            catch (InvalidOperationException) { return ""; }
            var root = parsed as Dictionary<string, object>;
            object raw, result;
            if (root == null || !root.TryGetValue("text", out raw) ||
                !root.TryGetValue("result", out result)) return "";
            string text = (raw as string ?? "").Trim().ToLowerInvariant();
            if (text.Length == 0 || text.Contains("[unk]") || (vocabulary != null && !vocabulary.Contains(text)))
                return "";
            var words = result as IList;
            if (words == null || words.Count == 0) return "";
            double total = 0;
            foreach (object item in words)
            {
                var word = item as Dictionary<string, object>;
                object score;
                if (word == null || !word.TryGetValue("conf", out score) ||
                    !(score is decimal || score is double || score is int)) return "";
                double confidence = Convert.ToDouble(score, CultureInfo.InvariantCulture);
                if (Double.IsNaN(confidence) || confidence < 0 || confidence > 1 ||
                    (vocabulary != null && confidence < 0.35)) return "";
                total += confidence;
            }
            return total / words.Count >= (vocabulary == null ? 0.35 : 0.65) ? text : "";
        }

        public void Dispose()
        {
            if (notes != IntPtr.Zero) { vosk_recognizer_free(notes); notes = IntPtr.Zero; }
            if (commands != IntPtr.Zero) { vosk_recognizer_free(commands); commands = IntPtr.Zero; }
            if (model != IntPtr.Zero) { vosk_model_free(model); model = IntPtr.Zero; }
        }

        internal static void SelfTest()
        {
            var phrases = new HashSet<string> { "computer help" };
            const string valid = "{\"text\":\" Computer HELP \",\"result\":[{\"conf\":1},{\"conf\":0.82}]}";
            if (Parse(valid, phrases) != "computer help" ||
                Parse(valid.Replace("0.82", "0.01"), phrases) != "" ||
                Parse(valid.Replace("HELP", "open"), phrases) != "" ||
                Parse(valid.Replace("HELP", "open"), null) != "computer open" ||
                Parse(valid.Replace("HELP", "[unk]"), null) != "" ||
                Parse("{\"text\":\"computer help\"}", phrases) != "" ||
                Parse("{\"text\":\"\"}", null) != "" || Parse("{", null) != "")
                throw new InvalidOperationException("Voice parser self-test failed.");
        }
    }
}
