// Stand-ins shaped like Muck's classes (names and visibility as in the game),
// and checks of what the cheats do to them.

using System;
using System.Collections.Generic;
using TabeshCheats;

public class GameManager
{
    public enum GameState { Loading, Playing, GameOver }
    public static GameState state;
}

public class PlayerStatus
{
    public static PlayerStatus Instance;
    public float hp = 10, shield = 0;
    public int maxHp = 100, maxShield = 50, updates;
    public float stamina { get; set; }
    public float maxStamina { get; set; } = 100;
    public float hunger { get; set; }
    public float maxHunger { get; set; } = 100;
    public void UpdateStats() { updates++; }
}

public class PlayerMovement
{
    public static PlayerMovement Instance { get; private set; } = new PlayerMovement();
    private float maxRunSpeed = 13f, maxWalkSpeed = 6.5f, jumpForce = 12f;
    private int jumps = 1;
    public int Jumps => jumps;
    public float[] Now => new[] { maxRunSpeed, maxWalkSpeed, jumpForce };
}

public class DayCycle { public static float time; }

public class InventoryItem
{
    public string name;
    public int amount, max = 69;
    public bool stackable = true;
    public ItemType type;
    public ItemTag tag;
    public int attackDamage, resourceDamage, armor;
    public float heal;
    public void Copy(InventoryItem item, int count) { name = item.name; max = item.max; amount = count; }
    public enum ItemType { Item, Axe, Pickaxe, Sword, Food, Bow }
    public enum ItemTag { None, Helmet, Arrow }
}

public class ItemManager
{
    public static ItemManager Instance = new ItemManager();
    public Dictionary<int, InventoryItem> allItems = new Dictionary<int, InventoryItem>();
    public InventoryItem GetItemByName(string name) => name == "Coin" ? new InventoryItem { name = "Coin" } : null;
}

public class InventoryCell
{
    public InventoryItem currentItem;
    public int updates;
    public void UpdateCell() { updates++; }
}

public class InventoryUI
{
    public static InventoryUI Instance = new InventoryUI();
    public List<InventoryCell> cells = new List<InventoryCell>();
    public object hotbar = null;
    public InventoryCell arrows = new InventoryCell();
    public List<InventoryItem> added = new List<InventoryItem>();
    public int AddItemToInventory(InventoryItem item) { added.Add(item); return 0; }
}

public class PowerupInventory
{
    public static PowerupInventory Instance = new PowerupInventory();
    private int[] powerups = new int[4];
    public int Total { get { int sum = 0; foreach (var n in powerups) sum += n; return sum; } }
}

public class PowerupUI
{
    public static PowerupUI Instance = new PowerupUI();
    public int shown;
    public void AddPowerup(int id) { shown++; }
}

public class MobType
{
    public enum MobBehaviour { Neutral, Enemy }
    public string name = "Goblin";
    public MobBehaviour behaviour = MobBehaviour.Enemy;
}

public class Spot { public int position = 7; }

public class HitableMob
{
    public float maxFractionHit;
    public int hits;
    public void Hit(int damage, float sharpness, int effect, int position, int weapon) { hits++; }
}

public class Mob
{
    public MobType mobType = new MobType();
    public HitableMob hitable { get; } = new HitableMob();
    public Spot transform = new Spot();
}

public class MobManager
{
    public static MobManager Instance = new MobManager();
    public Dictionary<int, Mob> mobs = new Dictionary<int, Mob>();
}

static class Test
{
    static int failures;

    static void Check(string what, bool ok)
    {
        Console.WriteLine((ok ? "ok: " : "FAIL: ") + what);
        if (!ok) failures++;
    }

    static int Main()
    {
        var lookups = new List<string>();
        var game = new Game(
            name => { lookups.Add(name); return Type.GetType(name); },
            type => Activator.CreateInstance(type));

        // As Tabesh writes it.
        var state = State.Parse("{\"enabled\":true,\"god\":true,\"materials\":false,\"stamina\":true," +
            "\"speed\":2.0,\"jump\":1.5,\"always_day\":true,\"one_hit\":true," +
            "\"actions\":[{\"seq\":1766000000001.0,\"id\":\"gold\",\"value\":100}]}");
        Check("the state is read", state != null && state.God && state.OneHit && state.Speed == 2 && state.Jump == 1.5f);
        Check("its buttons too", state.Actions.Count == 1 && state.Actions[0].Id == "gold" &&
            state.Actions[0].Value == 100 && state.Actions[0].Seq == 1766000000001.0);
        Check("half a file is ignored", State.Parse("{\"enabled\":tr") == null && State.Parse("") == null);

        // The plugin runs every frame, so it must cost the game next to nothing.
        PlayerStatus.Instance = new PlayerStatus();
        game.Apply(new State());
        game.Apply(State.Parse("{\"enabled\":true,\"one_hit\":true}"));
        game.Apply(State.Parse("{\"enabled\":false,\"god\":true,\"speed\":2.0}"));
        Check("with nothing switched on, the game is not looked at", lookups.Count == 0);

        GameManager.state = GameManager.GameState.Loading;
        game.Apply(state);
        Check("nothing happens outside a run", PlayerStatus.Instance.hp == 10 && !game.InRun);
        Check("nor do buttons", game.Run("gold", 5) == "Start a game first" && InventoryUI.Instance.added.Count == 0);

        GameManager.state = GameManager.GameState.Playing;
        var player = PlayerStatus.Instance;
        game.Apply(state);
        game.Apply(state);
        Check("god mode", player.hp == 100 && player.shield == 50);
        Check("stamina and hunger", player.stamina == 100 && player.hunger == 100);
        var now = PlayerMovement.Instance.Now;
        Check("speed and jump, not compounding", now[0] == 26 && now[1] == 13 && now[2] == 18);
        Check("always day", DayCycle.time == 0.25f);
        state.Enabled = false;
        game.Apply(state);
        now = PlayerMovement.Instance.Now;
        Check("switched off, movement is put back", now[0] == 13 && now[1] == 6.5f && now[2] == 12);

        game.Run("gold", 1000);
        var coin = InventoryUI.Instance.added[0];
        Check("coins", coin.name == "Coin" && coin.amount == 1000);

        var full = new InventoryCell { currentItem = new InventoryItem { amount = 3, max = 69 } };
        var tool = new InventoryCell { currentItem = new InventoryItem { amount = 1, stackable = false } };
        InventoryUI.Instance.cells.AddRange(new[] { full, tool, new InventoryCell() });
        Check("fill stacks", game.Run("fill_stacks", 0) == "Filled 1 stacks" &&
            full.currentItem.amount == 69 && full.updates == 1 && tool.currentItem.amount == 1);

        game.Run("powerups", 5);
        Check("power-ups", PowerupInventory.Instance.Total == 5 && PowerupUI.Instance.shown == 5 && player.updates == 1);

        var extra = State.Parse("{\"enabled\":true,\"infinite_jumps\":true,\"arrows\":true,\"free_chests\":true,\"free_craft\":true}");
        Check("the newer switches are read", extra.InfiniteJumps && extra.Arrows && extra.FreeChests && extra.FreeCraft);
        var quiver = InventoryUI.Instance.arrows;
        game.Apply(extra);
        Check("an empty quiver stays empty", quiver.currentItem == null && quiver.updates == 0);
        quiver.currentItem = new InventoryItem { amount = 2, max = 69 };
        game.Apply(extra);
        game.Apply(extra);
        Check("infinite arrows", quiver.currentItem.amount == 69 && quiver.updates == 1);
        Check("infinite jumps", PlayerMovement.Instance.Jumps == 2);

        var all = ItemManager.Instance.allItems;
        all[0] = new InventoryItem { name = "Wood Sword", type = InventoryItem.ItemType.Sword, attackDamage = 5, stackable = false };
        all[1] = new InventoryItem { name = "Gold Sword", type = InventoryItem.ItemType.Sword, attackDamage = 30, stackable = false };
        all[2] = new InventoryItem { name = "Helmet", tag = InventoryItem.ItemTag.Helmet, armor = 10, stackable = false };
        all[3] = new InventoryItem { name = "Arrow", tag = InventoryItem.ItemTag.Arrow, attackDamage = 3 };
        all[4] = new InventoryItem { name = "Rock" };
        InventoryUI.Instance.added.Clear();
        game.Run("best_gear", 0);
        var gear = InventoryUI.Instance.added;
        Check("best gear", gear.Count == 3 && gear.Exists(i => i.name == "Gold Sword" && i.amount == 1) &&
            gear.Exists(i => i.name == "Arrow" && i.amount == 69) && gear.Exists(i => i.name == "Helmet"));

        var goblin = new Mob();
        var boss = new Mob();
        boss.hitable.maxFractionHit = 0.25f;
        var villager = new Mob { mobType = new MobType { name = "Woodman" } };
        var cow = new Mob { mobType = new MobType { behaviour = MobType.MobBehaviour.Neutral } };
        foreach (var mob in new[] { goblin, boss, villager, cow }) MobManager.Instance.mobs.Add(MobManager.Instance.mobs.Count, mob);
        Check("kill all enemies", game.Run("kill_all", 0) == "Killed 2 enemies" && goblin.hitable.hits == 1 &&
            boss.hitable.hits == 5 && villager.hitable.hits == 0 && cow.hitable.hits == 0);

        int before = PowerupInventory.Instance.Total;
        game.Run("all_powerups", 0);
        Check("every power-up", PowerupInventory.Instance.Total == before + 4);

        game.Run("night", 0);
        Check("night", DayCycle.time == 0.75f);

        Check("each class is looked up only once", lookups.Count == new HashSet<string>(lookups).Count);

        Console.WriteLine(failures + " failures");
        return failures == 0 ? 0 : 1;
    }
}
