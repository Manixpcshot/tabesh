// Reads temperatures, power, clocks and fans with LibreHardwareMonitorLib and
// hands them to Tabesh through shared memory, one line per hardware or sensor.
// Tabesh starts it elevated; it ends with the launcher.
//
// It also holds the fan speeds the user chose. The limits are kept here, on the
// elevated side, whatever is asked: never below a floor, automatic again while
// anything is hot or the processor's temperature cannot be read, and always
// automatic once this program ends.
//
//   TabeshSensors <launcher process id>
//   TabeshSensors --once            prints one report, for testing

using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Globalization;
using System.IO.MemoryMappedFiles;
using System.Text;
using System.Threading;
using LibreHardwareMonitor.Hardware;

internal static class Program
{
    private const int Header = 8;
    private const int Bytes = 1 << 20;

    private const float Floor = 30;
    private const float PumpFloor = 60;
    private const float Hot = 85;
    private const float CooledDown = 75;

    /// <summary>The controls this program has taken over.</summary>
    private static readonly Dictionary<string, IControl> Taken = new Dictionary<string, IControl>();
    private static Dictionary<string, float> wanted = new Dictionary<string, float>();
    private static bool hot;
    private static bool blind = true;

    private static int Main(string[] args)
    {
        if (args.Length != 1)
            return 2;

        // Memory and USB controllers are left alone: OpenRGB drives lights
        // over the same buses. Drives are read by smartctl.
        var computer = new Computer
        {
            IsCpuEnabled = true,
            IsGpuEnabled = true,
            IsMotherboardEnabled = true,
            IsPsuEnabled = true,
        };
        computer.Open();
        try
        {
            if (args[0] == "--once")
            {
                Console.Write(Report(computer));
                return 0;
            }

            var launcher = Process.GetProcessById(int.Parse(args[0], CultureInfo.InvariantCulture));
            using (var map = MemoryMappedFile.OpenExisting("Local\\TabeshSensors", MemoryMappedFileRights.ReadWrite))
            using (var view = map.CreateViewAccessor(0, Bytes))
            {
                try
                {
                    do
                    {
                        wanted = Wanted();
                        Write(view, Encoding.UTF8.GetBytes(Report(computer)));
                        Fans(computer);
                    }
                    while (!launcher.WaitForExit(2000));
                }
                finally
                {
                    foreach (IControl control in Taken.Values)
                        control.SetDefault();
                }
            }
            return 0;
        }
        finally
        {
            computer.Close();
        }
    }

    /// <summary>The speeds the launcher asks for, by control.</summary>
    private static Dictionary<string, float> Wanted()
    {
        var found = new Dictionary<string, float>();
        try
        {
            using (var map = MemoryMappedFile.OpenExisting("Local\\TabeshFans", MemoryMappedFileRights.Read))
            using (var view = map.CreateViewAccessor(0, Bytes, MemoryMappedFileAccess.Read))
            {
                uint counter = view.ReadUInt32(0);
                uint length = view.ReadUInt32(4);
                if ((counter & 1) != 0 || length > 65536)
                    return wanted;
                var text = new byte[length];
                view.ReadArray(Header, text, 0, text.Length);
                Thread.MemoryBarrier();
                if (view.ReadUInt32(0) != counter)
                    return wanted;
                foreach (string line in Encoding.UTF8.GetString(text).Split('\n'))
                {
                    string[] fields = line.Split('\t');
                    float percent;
                    if (fields.Length == 2 && float.TryParse(fields[1], NumberStyles.Float, CultureInfo.InvariantCulture, out percent))
                        found[fields[0]] = percent;
                }
            }
        }
        catch (Exception)
        {
            // Nothing asked for: the launcher has not made it.
        }
        return found;
    }

    private static IEnumerable<IHardware> All(IEnumerable<IHardware> hardware)
    {
        foreach (IHardware device in hardware)
        {
            yield return device;
            foreach (IHardware part in All(device.SubHardware))
                yield return part;
        }
    }

    /// <summary>Applies what was asked for, or gives the fans back.</summary>
    private static void Fans(Computer computer)
    {
        float highest = 0;
        bool processor = false;
        foreach (IHardware device in All(computer.Hardware))
        {
            bool cpu = device.HardwareType == HardwareType.Cpu;
            if (!cpu && !device.HardwareType.ToString().StartsWith("Gpu", StringComparison.Ordinal))
                continue;
            foreach (ISensor sensor in device.Sensors)
            {
                if (sensor.SensorType != SensorType.Temperature || sensor.Value == null)
                    continue;
                // Margins, not temperatures, and spots that always run higher.
                if (sensor.Name.Contains("Distance") || sensor.Name.Contains("Hot Spot") || sensor.Name.Contains("Junction"))
                    continue;
                float value = sensor.Value.Value;
                processor |= cpu && value > 0;
                highest = Math.Max(highest, value);
            }
        }
        blind = !processor;
        hot = highest >= Hot || (hot && highest > CooledDown);

        foreach (IHardware device in All(computer.Hardware))
        {
            foreach (ISensor sensor in device.Sensors)
            {
                IControl control = sensor.Control;
                if (control == null)
                    continue;
                string id = sensor.Identifier.ToString();
                float percent;
                try
                {
                    if (!blind && !hot && wanted.TryGetValue(id, out percent))
                    {
                        float floor = sensor.Name.IndexOf("pump", StringComparison.OrdinalIgnoreCase) >= 0 ? PumpFloor : Floor;
                        Taken[id] = control;
                        control.SetSoftware(Math.Max(floor, Math.Min(100, percent)));
                    }
                    else if (Taken.Remove(id))
                    {
                        control.SetDefault();
                    }
                }
                catch (Exception)
                {
                    // One board's fault must not stop the others.
                }
            }
        }
    }

    /// <summary>The counter is odd while the text is being written.</summary>
    private static void Write(MemoryMappedViewAccessor view, byte[] text)
    {
        if (text.Length > Bytes - Header)
            return;
        uint counter = view.ReadUInt32(0) | 1;
        view.Write(0, counter);
        Thread.MemoryBarrier();
        view.Write(4, (uint)text.Length);
        view.WriteArray(Header, text, 0, text.Length);
        Thread.MemoryBarrier();
        view.Write(0, unchecked(counter + 1));
    }

    private static string Report(Computer computer)
    {
        var report = new StringBuilder();
        foreach (IHardware hardware in computer.Hardware)
        {
            report.Append("H\t").Append(hardware.HardwareType).Append('\t').Append(Clean(hardware.Name)).Append('\n');
            Append(report, hardware);
        }
        return report.ToString();
    }

    private static void Append(StringBuilder report, IHardware hardware)
    {
        try
        {
            hardware.Update();
        }
        catch (Exception)
        {
            // One faulty device must not hide the others.
            return;
        }
        foreach (ISensor sensor in hardware.Sensors)
        {
            float? value = sensor.Value;
            if (value == null || float.IsNaN(value.Value) || float.IsInfinity(value.Value))
                continue;
            report.Append("S\t").Append(sensor.SensorType).Append('\t').Append(Clean(sensor.Name)).Append('\t')
                .Append(value.Value.ToString("0.###", CultureInfo.InvariantCulture)).Append('\n');
            if (sensor.Control != null)
            {
                string id = sensor.Identifier.ToString();
                string state = !wanted.ContainsKey(id) ? "auto" : blind ? "blind" : hot ? "hot" : "manual";
                report.Append("C\t").Append(id).Append('\t').Append(Clean(sensor.Name)).Append('\t').Append(state).Append('\n');
            }
        }
        // A motherboard's sensor chips belong to it.
        foreach (IHardware part in hardware.SubHardware)
            Append(report, part);
    }

    private static string Clean(string name) => name.Replace('\t', ' ').Replace('\n', ' ').Replace('\r', ' ');
}
