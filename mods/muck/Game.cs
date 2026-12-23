// The cheats themselves, written against the game's classes by name, so that
// this file needs neither Unity nor the game to build and be tested. A game
// update can at worst stop a cheat from working.

using System;
using System.Collections;
using System.Collections.Generic;
using System.Globalization;
using System.Reflection;
using System.Text;

namespace TabeshCheats
{
    /// What `state.json` says is switched on.
    public class State
    {
        public bool Enabled, God, Stamina, OneHit, AlwaysDay;
        public bool InfiniteJumps, Arrows, FreeChests, FreeCraft;
        public float Speed = 1f, Jump = 1f;
        public List<Action> Actions = new List<Action>();

        public class Action
        {
            public double Seq;
            public string Id;
            public int Value;
        }

        /// Null when the text is not (yet) a whole state.
        public static State Parse(string text)
        {
            var root = Json.Parse(text) as Dictionary<string, object>;
            if (root == null) return null;
            var state = new State
            {
                Enabled = Flag(root, "enabled"),
                God = Flag(root, "god"),
                Stamina = Flag(root, "stamina"),
                OneHit = Flag(root, "one_hit"),
                AlwaysDay = Flag(root, "always_day"),
                InfiniteJumps = Flag(root, "infinite_jumps"),
                Arrows = Flag(root, "arrows"),
                FreeChests = Flag(root, "free_chests"),
                FreeCraft = Flag(root, "free_craft"),
                Speed = Factor(root, "speed"),
                Jump = Factor(root, "jump"),
            };
            object actions;
            if (root.TryGetValue("actions", out actions) && actions is List<object>)
            {
                foreach (var item in (List<object>)actions)
                {
                    var action = item as Dictionary<string, object>;
                    if (action == null) continue;
                    object id;
                    action.TryGetValue("id", out id);
                    state.Actions.Add(new Action
                    {
                        Seq = Number(action, "seq", 0),
                        Id = id as string ?? "",
                        Value = (int)Number(action, "value", 0),
                    });
                }
            }
            return state;
        }

        static bool Flag(Dictionary<string, object> map, string key)
        {
            object value;
            return map.TryGetValue(key, out value) && value is bool && (bool)value;
        }

        static double Number(Dictionary<string, object> map, string key, double otherwise)
        {
            object value;
            return map.TryGetValue(key, out value) && value is double ? (double)value : otherwise;
        }

        static float Factor(Dictionary<string, object> map, string key)
        {
            return (float)Math.Max(0.5, Math.Min(5, Number(map, key, 1)));
        }
    }

    /// Just enough JSON for the state file.
    public static class Json
    {
        public static object Parse(string text)
        {
            try
            {
                int at = 0;
                return Value(text, ref at);
            }
            catch (Exception)
            {
                return null;
            }
        }

        static char Next(string text, ref int at)
        {
            while (char.IsWhiteSpace(text[at])) at++;
            return text[at];
        }

        static object Value(string text, ref int at)
        {
            char first = Next(text, ref at);
            if (first == '{')
            {
                var map = new Dictionary<string, object>();
                at++;
                while (Next(text, ref at) != '}')
                {
                    var key = (string)Value(text, ref at);
                    if (Next(text, ref at) != ':') throw new FormatException();
                    at++;
                    map[key] = Value(text, ref at);
                    if (Next(text, ref at) == ',') at++;
                }
                at++;
                return map;
            }
            if (first == '[')
            {
                var list = new List<object>();
                at++;
                while (Next(text, ref at) != ']')
                {
                    list.Add(Value(text, ref at));
                    if (Next(text, ref at) == ',') at++;
                }
                at++;
                return list;
            }
            if (first == '"')
            {
                var result = new StringBuilder();
                for (at++; text[at] != '"'; at++)
                {
                    if (text[at] == '\\') at++;
                    result.Append(text[at]);
                }
                at++;
                return result.ToString();
            }
            int start = at;
            while (at < text.Length && ",}] \r\n\t".IndexOf(text[at]) < 0) at++;
            var word = text.Substring(start, at - start);
            if (word == "true") return true;
            if (word == "false") return false;
            if (word == "null") return null;
            return double.Parse(word, CultureInfo.InvariantCulture);
        }
    }

    public class Game
    {
        const BindingFlags All = BindingFlags.Public | BindingFlags.NonPublic |
                                 BindingFlags.Instance | BindingFlags.Static | BindingFlags.FlattenHierarchy;

        readonly Func<string, Type> lookup;
        // Looking a class up by name searches every class in the game, which
        // done every frame cost most of the frame rate.
        readonly Dictionary<string, Type> types = new Dictionary<string, Type>();
        /// Makes an empty Unity object of a type.
        readonly Func<Type, object> create;
        readonly Random random = new Random();

        // The player's movement as the game set it, to scale and to put back.
        object moving;
        float run, walk, jump;
        bool changed;

        public Game(Func<string, Type> find, Func<Type, object> create)
        {
            lookup = find;
            this.create = create;
        }

        public bool InRun
        {
            get
            {
                var state = Static("GameManager", "state");
                return state != null && state.ToString() == "Playing" && Instance("PlayerStatus") != null;
            }
        }

        /// Call every frame.
        public void Apply(State state)
        {
            bool on = state.Enabled;
            // Nothing switched on and nothing to put back. One hit, free chests
            // and free crafting are not here: their patches on the game read the
            // state by themselves.
            if (!changed && !(on && (state.God || state.Stamina || state.AlwaysDay ||
                                     state.InfiniteJumps || state.Arrows ||
                                     state.Speed != 1f || state.Jump != 1f)))
            {
                return;
            }
            var player = Instance("PlayerStatus");
            if (player == null || !InRun)
            {
                return;
            }
            if (on && state.God)
            {
                Set(player, "hp", Convert.ToSingle(Get(player, "maxHp")));
                Set(player, "shield", Convert.ToSingle(Get(player, "maxShield")));
            }
            if (on && state.Stamina)
            {
                Set(player, "stamina", Get(player, "maxStamina"));
                Set(player, "hunger", Get(player, "maxHunger"));
            }
            Move(on ? state.Speed : 1f, on ? state.Jump : 1f);
            // Jumps left in the air; the game counts them again on landing.
            if (on && state.InfiniteJumps)
            {
                var movement = Instance("PlayerMovement");
                if (movement != null) Set(movement, "jumps", 2);
            }
            if (on && state.Arrows) KeepArrows();
            if (on && state.AlwaysDay) SetStatic("DayCycle", "time", 0.25f);
        }

        void Move(float speed, float height)
        {
            var player = Instance("PlayerMovement");
            if (player == null) return;
            if (!ReferenceEquals(player, moving))
            {
                moving = player;
                run = Convert.ToSingle(Get(player, "maxRunSpeed"));
                walk = Convert.ToSingle(Get(player, "maxWalkSpeed"));
                jump = Convert.ToSingle(Get(player, "jumpForce"));
                changed = false;
            }
            if (speed == 1f && height == 1f && !changed) return;
            Set(player, "maxRunSpeed", run * speed);
            Set(player, "maxWalkSpeed", walk * speed);
            Set(player, "jumpForce", jump * height);
            changed = speed != 1f || height != 1f;
        }

        /// A button. Returns what to tell the player.
        public string Run(string id, int value)
        {
            if (!InRun) return "Start a game first";
            switch (id)
            {
                case "gold":
                    GiveCoins(value);
                    return "+" + value + " coins";
                case "fill_stacks":
                    return "Filled " + FillStacks() + " stacks";
                case "powerups":
                    GivePowerups(value);
                    return "+" + value + " power-ups";
                case "morning":
                    SetStatic("DayCycle", "time", 0.25f);
                    return "Daytime";
                case "night":
                    SetStatic("DayCycle", "time", 0.75f);
                    return "Night";
                case "kill_all":
                    return "Killed " + KillEnemies() + " enemies";
                case "best_gear":
                    return "Added " + GiveBestGear() + " items";
                case "all_powerups":
                    GiveEveryPowerup();
                    return "One of every power-up";
                default:
                    return "Unknown cheat";
            }
        }

        void GiveCoins(int amount)
        {
            var coin = Call(Instance("ItemManager"), "GetItemByName", "Coin");
            if (coin != null) Give(coin, amount);
        }

        bool Give(object item, int amount)
        {
            var bag = Instance("InventoryUI");
            if (bag == null) return false;
            var copy = create(item.GetType());
            Call(copy, "Copy", item, amount);
            Call(bag, "AddItemToInventory", copy);
            return true;
        }

        /// The strongest weapon, tool, arrow, armour piece and food the game
        /// has, judged by their numbers rather than by name.
        int GiveBestGear()
        {
            var all = Get(Instance("ItemManager"), "allItems") as IDictionary;
            if (all == null) return 0;
            var best = new SortedDictionary<string, object>();
            var scores = new Dictionary<string, float>();
            foreach (var item in all.Values)
            {
                string type = Get(item, "type").ToString(), tag = Get(item, "tag").ToString();
                string slot, stat;
                if (tag == "Helmet" || tag == "Torso" || tag == "Legs" || tag == "Feet") { slot = tag; stat = "armor"; }
                else if (tag == "Arrow") { slot = tag; stat = "attackDamage"; }
                else if (type == "Sword" || type == "Bow") { slot = type; stat = "attackDamage"; }
                else if (type == "Axe" || type == "Pickaxe") { slot = type; stat = "resourceDamage"; }
                else if (type == "Food") { slot = type; stat = "heal"; }
                else continue;
                float score = Convert.ToSingle(Get(item, stat));
                if (scores.ContainsKey(slot) && scores[slot] >= score) continue;
                scores[slot] = score;
                best[slot] = item;
            }
            int given = 0;
            foreach (var item in best.Values)
            {
                if (Give(item, (bool)Get(item, "stackable") ? (int)Get(item, "max") : 1)) given++;
            }
            return given;
        }

        int KillEnemies()
        {
            var mobs = Get(Instance("MobManager"), "mobs") as IDictionary;
            if (mobs == null) return 0;
            int killed = 0;
            // A copy: the dead leave the list.
            var list = new List<object>();
            foreach (var mob in mobs.Values) list.Add(mob);
            foreach (var mob in list)
            {
                if (mob == null || mob.Equals(null)) continue;
                var kind = Get(mob, "mobType");
                // Villagers and animals are not enemies, as the game counts them.
                if (Get(kind, "behaviour").ToString() == "Neutral" || (string)Get(kind, "name") == "Woodman") continue;
                var target = Get(mob, "hitable");
                var position = Get(Get(mob, "transform"), "position");
                // Bosses take at most a part of their health from one hit.
                float part = Convert.ToSingle(Get(target, "maxFractionHit") ?? 0f);
                int hits = part > 0f ? Math.Min(100, (int)Math.Ceiling(1f / part) + 1) : 1;
                for (int i = 0; i < hits; i++) Call(target, "Hit", 1000000, 100f, 0, position, 0);
                killed++;
            }
            return killed;
        }

        void KeepArrows()
        {
            var cell = Get(Instance("InventoryUI"), "arrows");
            var arrows = Get(cell, "currentItem");
            if (arrows == null || arrows.Equals(null) || (int)Get(arrows, "amount") >= (int)Get(arrows, "max")) return;
            Set(arrows, "amount", Get(arrows, "max"));
            Call(cell, "UpdateCell");
        }

        void GiveEveryPowerup()
        {
            var owned = (int[])Get(Instance("PowerupInventory"), "powerups");
            if (owned == null) return;
            for (int id = 0; id < owned.Length; id++) AddPowerup(owned, id);
            Call(Instance("PlayerStatus"), "UpdateStats");
        }

        void AddPowerup(int[] owned, int id)
        {
            owned[id]++;
            var panel = Instance("PowerupUI");
            if (panel != null) Call(panel, "AddPowerup", id);
        }

        int FillStacks()
        {
            var bag = Instance("InventoryUI");
            int filled = 0;
            foreach (var cell in (IEnumerable)Get(bag, "cells"))
            {
                var item = Get(cell, "currentItem");
                // Unity's destroyed objects are not null but equal it.
                if (item == null || item.Equals(null) || !(bool)Get(item, "stackable")) continue;
                Set(item, "amount", Get(item, "max"));
                Call(cell, "UpdateCell");
                filled++;
            }
            var hotbar = Get(bag, "hotbar");
            if (hotbar != null) Call(hotbar, "UpdateHotbar");
            return filled;
        }

        void GivePowerups(int count)
        {
            var inventory = Instance("PowerupInventory");
            var owned = (int[])Get(inventory, "powerups");
            if (owned == null || owned.Length == 0) return;
            for (int i = 0; i < count; i++) AddPowerup(owned, random.Next(owned.Length));
            Call(Instance("PlayerStatus"), "UpdateStats");
        }

        // ---------------- reflection ----------------

        Type find(string name)
        {
            Type type;
            if (!types.TryGetValue(name, out type))
            {
                type = lookup(name);
                types[name] = type;
            }
            return type;
        }

        object Instance(string type)
        {
            var value = Static(type, "Instance");
            return value == null || value.Equals(null) ? null : value;
        }

        object Static(string type, string name)
        {
            var found = find(type);
            if (found == null) return null;
            var field = found.GetField(name, All);
            if (field != null) return field.GetValue(null);
            var property = found.GetProperty(name, All);
            return property == null ? null : property.GetValue(null, null);
        }

        void SetStatic(string type, string name, object value)
        {
            var found = find(type);
            var field = found == null ? null : found.GetField(name, All);
            if (field != null) field.SetValue(null, value);
        }

        static object Get(object target, string name)
        {
            if (target == null) return null;
            var type = target.GetType();
            var field = type.GetField(name, All);
            if (field != null) return field.GetValue(target);
            var property = type.GetProperty(name, All);
            return property == null ? null : property.GetValue(target, null);
        }

        static void Set(object target, string name, object value)
        {
            var type = target.GetType();
            var field = type.GetField(name, All);
            if (field != null)
            {
                field.SetValue(target, value);
                return;
            }
            var property = type.GetProperty(name, All);
            if (property != null) property.SetValue(target, value, null);
        }

        static object Call(object target, string name, params object[] arguments)
        {
            if (target == null) return null;
            foreach (var method in target.GetType().GetMethods(All))
            {
                if (method.Name == name && method.GetParameters().Length == arguments.Length)
                {
                    return method.Invoke(target, arguments);
                }
            }
            return null;
        }
    }
}
