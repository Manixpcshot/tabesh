// Reads temperatures, power, clocks and fans with LibreHardwareMonitorLib and
// hands them to Tabesh through shared memory, one line per hardware or sensor.
// Tabesh starts it elevated; it ends with the launcher.
//
//   TabeshSensors <launcher process id>
//   TabeshSensors --once            prints one report, for testing

using System;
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
                do
                {
                    Write(view, Encoding.UTF8.GetBytes(Report(computer)));
                }
                while (!launcher.WaitForExit(2000));
            }
            return 0;
        }
        finally
        {
            computer.Close();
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
        }
        // A motherboard's sensor chips belong to it.
        foreach (IHardware part in hardware.SubHardware)
            Append(report, part);
    }

    private static string Clean(string name) => name.Replace('\t', ' ').Replace('\n', ' ').Replace('\r', ' ');
}
