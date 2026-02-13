// Sensor reader using LibreHardwareMonitor with retries and delays
// Compile with: csc.exe /r:LibreHardwareMonitorLib.dll /out:SensorReader.exe SensorReader.cs
using System;
using System.Collections.Generic;
using LibreHardwareMonitor.Hardware;

class SensorReader
{
    public struct SensorData {
        public string Id;
        public string Name;
        public float Value;
        public string Type;
    }

    static void Main()
    {
        var sensors = new List<SensorData>();
        var debugInfo = new List<string>();
        
        // Add Trace Listener to capture LHM logs (Driver errors etc)
        var traceLog = new System.IO.StringWriter();
        var listener = new System.Diagnostics.TextWriterTraceListener(traceLog);
        System.Diagnostics.Trace.Listeners.Add(listener);
        
        bool isAdmin = false;
        try {
            using (var identity = System.Security.Principal.WindowsIdentity.GetCurrent()) {
                var principal = new System.Security.Principal.WindowsPrincipal(identity);
                isAdmin = principal.IsInRole(System.Security.Principal.WindowsBuiltInRole.Administrator);
            }
        } catch {}

        try
        {
            var computer = new Computer
            {
                IsCpuEnabled = true,
                IsGpuEnabled = true,
                IsMemoryEnabled = true,
                IsMotherboardEnabled = true,
                IsControllerEnabled = true,
                IsStorageEnabled = true,
                IsPsuEnabled = true,
                IsBatteryEnabled = true,
                IsNetworkEnabled = true
            };
            
            computer.Open();
            computer.Accept(new UpdateVisitor()); 
            System.Threading.Thread.Sleep(500); 
            computer.Accept(new UpdateVisitor());
            
            GetSensorsVisitor visitor = new GetSensorsVisitor(sensors);
            computer.Accept(visitor);
            
            // Dump full tree
            var treeDump = new List<string>();
            computer.Accept(new DumpTreeVisitor(treeDump));
            
            // Collect trace logs
            System.Diagnostics.Trace.Flush();
            string[] logs = traceLog.ToString().Split(new[] { '\r', '\n' }, StringSplitOptions.RemoveEmptyEntries);
            treeDump.Add("--- Trace Log ---");
            treeDump.AddRange(logs);
            debugInfo.AddRange(logs);
            
            // Execute external probe if exists
            try {
                if (System.IO.File.Exists("WmiProbe.exe")) {
                    treeDump.Add("--- WmiProbe Output ---");
                    var proc = new System.Diagnostics.Process {
                        StartInfo = new System.Diagnostics.ProcessStartInfo {
                            FileName = "WmiProbe.exe",
                            UseShellExecute = false,
                            RedirectStandardOutput = true,
                            CreateNoWindow = true
                        }
                    };
                    proc.Start();
                    string output = proc.StandardOutput.ReadToEnd();
                    proc.WaitForExit();
                    treeDump.AddRange(output.Split(new[] { '\r', '\n' }, StringSplitOptions.RemoveEmptyEntries));
                }
            } catch {}

            try { System.IO.File.WriteAllLines("tree.json", treeDump); } catch {}

            computer.Close();
        }
        catch (Exception ex)
        {
            Console.WriteLine("{\"error\": \"" + ex.Message.Replace("\"", "'") + "\"}");
            return;
        }

        // Output JSON
        Console.Write("{\"IsAdmin\":" + (isAdmin ? "true" : "false") + ",\"sensors\":[");
        bool first = true;
        foreach (var s in sensors)
        {
            if (!first) Console.Write(",");
            Console.Write("{\"Id\":\"" + s.Id + "\",\"Name\":\"" + s.Name + "\",\"Value\":" + s.Value.ToString("F1", System.Globalization.CultureInfo.InvariantCulture) + ",\"Type\":\"" + s.Type + "\"}");
            first = false;
        }
        Console.Write("],\"debug\":[");
        // ...
        Console.WriteLine("]}");
    }

    public class UpdateVisitor : IVisitor
    {
        public void VisitComputer(IComputer computer)
        {
            computer.Traverse(this);
        }
        public void VisitHardware(IHardware hardware)
        {
            hardware.Update();
            foreach (var subHardware in hardware.SubHardware) subHardware.Accept(this);
        }
        public void VisitSensor(ISensor sensor) { }
        public void VisitParameter(IParameter parameter) { }
    }

    public class GetSensorsVisitor : IVisitor
    {
        private List<SensorData> _sensors;
        public GetSensorsVisitor(List<SensorData> sensors) { _sensors = sensors; }

        public void VisitComputer(IComputer computer)
        {
            computer.Traverse(this);
        }
        public void VisitHardware(IHardware hardware)
        {
            foreach (var sensor in hardware.Sensors) sensor.Accept(this);
            foreach (var subHardware in hardware.SubHardware) subHardware.Accept(this);
        }
        public void VisitSensor(ISensor sensor)
        {
            if (sensor.Value.HasValue)
            {
                float val = sensor.Value.Value;
                // Capture likely valid data (allow 0 for fans/temps as previously decided)
                if (val >= 0 || sensor.SensorType == SensorType.Temperature) 
                {
                    if (sensor.SensorType == SensorType.Temperature || 
                        sensor.SensorType == SensorType.Fan || 
                        sensor.SensorType == SensorType.Control ||
                        sensor.SensorType == SensorType.Voltage ||
                        sensor.SensorType == SensorType.Power ||
                        sensor.SensorType == SensorType.Clock ||
                        sensor.SensorType == SensorType.Load) {
                         _sensors.Add(new SensorData {
                             Id = sensor.Identifier.ToString(),
                             Name = sensor.Name,
                             Value = val,
                             Type = sensor.SensorType.ToString()
                         });
                     }
                }
            }
        }
        public void VisitParameter(IParameter parameter) { }
    }

    public class DumpTreeVisitor : IVisitor
    {
        private List<string> _lines;
        private int _indent = 0;
        public DumpTreeVisitor(List<string> lines) { _lines = lines; }

        public void VisitComputer(IComputer computer)
        {
            _lines.Add("Computer");
            computer.Traverse(this);
        }
        public void VisitHardware(IHardware hardware)
        {
            _indent++;
            _lines.Add(new String(' ', _indent * 2) + "Hardware: " + hardware.Name + " (" + hardware.HardwareType + ")");
            foreach (var sensor in hardware.Sensors) sensor.Accept(this);
            foreach (var subHardware in hardware.SubHardware) subHardware.Accept(this);
            _indent--;
        }
        public void VisitSensor(ISensor sensor)
        {
            _lines.Add(new String(' ', (_indent + 1) * 2) + "Sensor: " + sensor.Name + " [" + sensor.SensorType + "] = " + sensor.Value);
        }
        public void VisitParameter(IParameter parameter) { }
    }
}
