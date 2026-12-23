// The BepInEx plugin: reads `state.json` beside itself, which Tabesh writes,
// and reports in `status.json` that the game is listening.

using System;
using System.IO;
using System.Reflection;
using BepInEx;
using HarmonyLib;
using UnityEngine;

namespace TabeshCheats
{
    [BepInPlugin("io.github.manixpcshot.tabesh.cheats", "Tabesh Cheats", "1.0.0")]
    public class Plugin : BaseUnityPlugin
    {
        void Awake()
        {
            // Some games destroy BepInEx's own object, so keep one of ours.
            var host = new GameObject("TabeshCheats") { hideFlags = HideFlags.HideAndDontSave };
            DontDestroyOnLoad(host);
            host.AddComponent<Cheats>().Folder = Path.GetDirectoryName(Info.Location);
            try
            {
                var harmony = new Harmony("io.github.manixpcshot.tabesh.cheats");
                Patch(harmony, "PlayerStatus", "HandleDamage", "TakeDamage");
                Patch(harmony, "HitableMob", "Hit", "Hit");
                Patch(harmony, "HitableResource", "Hit", "Hit");
                Patch(harmony, "LootContainerInteract", "Interact", "OpenChest");
                Patch(harmony, "InventoryUI", "IsCraftable", "Craftable");
            }
            catch (Exception error)
            {
                Logger.LogError(error);
            }
        }

        void Patch(Harmony harmony, string type, string method, string prefix)
        {
            var target = AccessTools.Method(AccessTools.TypeByName(type), method);
            if (target == null)
            {
                Logger.LogWarning("Not found: " + type + "." + method);
                return;
            }
            var patch = typeof(Cheats).GetMethod(prefix, BindingFlags.Static | BindingFlags.NonPublic);
            harmony.Patch(target, new HarmonyMethod(patch));
        }
    }

    public class Cheats : MonoBehaviour
    {
        public string Folder;

        static State state = new State();
        readonly Game game = new Game(
            name => AccessTools.TypeByName(name),
            type => ScriptableObject.CreateInstance(type));
        string text = "", message = "";
        double done;
        bool first = true;
        float poll, beat, shown;

        // Harmony: false skips the game's method.
        static bool TakeDamage()
        {
            return !(state.Enabled && state.God);
        }

        static void Hit(ref int damage)
        {
            if (state.Enabled && state.OneHit) damage = 1000000;
        }

        static void OpenChest(object __instance)
        {
            if (state.Enabled && state.FreeChests) Traverse.Create(__instance).Field("price").SetValue(0);
        }

        // Ingredients the player does have are still used up.
        static bool Craftable(ref bool __result)
        {
            if (!(state.Enabled && state.FreeCraft)) return true;
            __result = true;
            return false;
        }

        void Start()
        {
            // Otherwise nothing happens while Tabesh's menu has the focus.
            Application.runInBackground = true;
            // OnGUI only draws a label, so Unity can skip its layout pass.
            useGUILayout = false;
        }

        void Update()
        {
            poll += Time.unscaledDeltaTime;
            beat += Time.unscaledDeltaTime;
            if (poll >= 0.25f)
            {
                poll = 0f;
                Guard(Read);
            }
            if (beat >= 1f)
            {
                beat = 0f;
                Guard(Report);
            }
            Guard(() => game.Apply(state));
            Guard(Borderless);
        }

        // Muck starts in exclusive full screen, which Windows minimises as soon
        // as Tabesh's menu takes the focus.
        static void Borderless()
        {
            if (Screen.fullScreenMode == FullScreenMode.ExclusiveFullScreen)
            {
                Screen.fullScreenMode = FullScreenMode.FullScreenWindow;
            }
        }

        void Guard(System.Action step)
        {
            try
            {
                step();
            }
            catch (Exception error)
            {
                Debug.LogWarning("[Tabesh] " + error.Message);
            }
        }

        void Read()
        {
            var path = Path.Combine(Folder, "state.json");
            if (!File.Exists(path))
            {
                state = new State();
                text = "";
                return;
            }
            var next = File.ReadAllText(path);
            if (next == text) return;
            var parsed = State.Parse(next);
            if (parsed == null) return;
            text = next;
            state = parsed;
            foreach (var action in state.Actions)
            {
                if (action.Seq <= done) continue;
                done = action.Seq;
                // Buttons pressed before the game started are not replayed.
                if (!first && state.Enabled) Say(game.Run(action.Id, action.Value));
            }
            if (first && state.Enabled) Say("Tabesh cheats ready  (Alt+W)");
            first = false;
        }

        void Report()
        {
            var run = game.InRun ? "true" : "false";
            File.WriteAllText(
                Path.Combine(Folder, "status.json"),
                "{\"in_run\":" + run + ",\"in_wave\":" + run + "}");
        }

        void Say(string words)
        {
            message = words;
            shown = Time.unscaledTime + 3f;
        }

        void OnGUI()
        {
            if (Time.unscaledTime >= shown) return;
            var style = new GUIStyle(GUI.skin.label) { fontSize = 24, fontStyle = FontStyle.Bold };
            style.normal.textColor = Color.black;
            GUI.Label(new Rect(26, 26, 900, 40), message, style);
            style.normal.textColor = new Color(1f, 0.85f, 0.2f);
            GUI.Label(new Rect(24, 24, 900, 40), message, style);
        }
    }
}
