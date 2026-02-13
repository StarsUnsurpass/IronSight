using System;
using System.Management;
using System.Collections.Generic;

class LenovoWatcher
{
    static void Main()
    {
        var sensors = new List<string>();
        bool isAdmin = false;

        try {
            using (var identity = System.Security.Principal.WindowsIdentity.GetCurrent()) {
                var principal = new System.Security.Principal.WindowsPrincipal(identity);
                isAdmin = principal.IsInRole(System.Security.Principal.WindowsBuiltInRole.Administrator);
            }
        } catch {}

        if (isAdmin) {
            try {
                // Connect to WMI
                var scope = new ManagementScope("root\\wmi");
                scope.Connect();
                
                // Query for the Fan Method class instance
                var query = new ObjectQuery("SELECT * FROM LENOVO_FAN_METHOD");
                var searcher = new ManagementObjectSearcher(scope, query);
                
                foreach (ManagementObject obj in searcher.Get()) {
                    // Try getting Fan 1 and Fan 2 (IDs 0 and 1 usually)
                    for(int i=0; i<2; i++) {
                        try {
                            var inParams = obj.GetMethodParameters("Fan_GetCurrentFanSpeed");
                            inParams["FanID"] = (byte)i;
                            
                            var outParams = obj.InvokeMethod("Fan_GetCurrentFanSpeed", inParams, null);
                            // The output is likely UInt16 based on probe
                            uint speed = 0;
                            if (outParams["CurrentFanSpeed"] != null) {
                                speed = Convert.ToUInt32(outParams["CurrentFanSpeed"]);
                            }

                            // Fan 1 (CPU) and Fan 2 (GPU) usually
                            string name = (i == 0) ? "CPU Fan" : "GPU Fan";
                            
                            // Always output if we get a result, even if 0 (stopped)
                            // But usually we only want to show if detected.
                            // Let's assume valid if no exception.
                            sensors.Add(string.Format("{{\"Id\":\"Lenovo/Fan/{0}\",\"Name\":\"{1}\",\"Value\":{2},\"Type\":\"Fan\"}}", i, name, speed));
                            
                        } catch {}
                    }
                    
                    // Try getting Temps (Fan_GetCurrentSensorTemperature)
                    // IDs 0-7 are common scan range
                    for(int i=0; i<8; i++) {
                        try {
                             var inParams = obj.GetMethodParameters("Fan_GetCurrentSensorTemperature");
                             inParams["SensorID"] = (byte)i;
                             var outParams = obj.InvokeMethod("Fan_GetCurrentSensorTemperature", inParams, null);
                             uint tempRaw = Convert.ToUInt32(outParams["CurrentSensorTemperature"]);
                             // Verify encoding. Is it degrees C? Often it is. Or Kelvin? Or 0.1C?
                             // User probe said "MaxSensorTemperature = 0", so maybe these aren't populated.
                             // But let's check. If > 0 and < 150, assume Celsius.
                             if (tempRaw > 0 && tempRaw < 120) {
                                  sensors.Add(string.Format("{{\"Id\":\"Lenovo/Temp/{0}\",\"Name\":\"Lenovo Sensor #{0}\",\"Value\":{1},\"Type\":\"Temperature\"}}", i, tempRaw));
                             }
                        } catch {}
                    }
                }
            } catch {}
        }

        Console.Write("{\"IsAdmin\":" + (isAdmin ? "true" : "false") + ", \"sensors\":[");
        Console.Write(String.Join(",", sensors));
        Console.WriteLine("]}");
    }
}
