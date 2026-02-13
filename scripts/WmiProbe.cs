using System;
using System.Management;

class WmiProbe
{
    static void Main()
    {
        try {
            Console.WriteLine("--- WmiProbe Start ---");
            var searcher = new ManagementObjectSearcher("root\\wmi", "SELECT * FROM LENOVO_GAMEZONE_DATA");
            foreach (ManagementObject obj in searcher.Get()) {
                Console.WriteLine("LENOVO_GAMEZONE_DATA found:");
                foreach (var prop in obj.Properties) {
                     string pVal = prop.Value != null ? prop.Value.ToString() : "null";
                     Console.WriteLine("  [Prop] " + prop.Name + " = " + pVal);
                }
            }
        } catch (Exception ex) { Console.WriteLine("GameZone WMI Error: " + ex.Message); }

        string[] extraClasses = new[] { 
            "LENOVO_FAN_TABLE_DATA", 
            "LENOVO_GAMEZONE_TEMP_EVENT", 
            "LENOVO_FAN_METHOD",
            "LENOVO_CPU_METHOD"
        };

        foreach (var className in extraClasses) {
            try {
                // List properties of instances
                var searcher = new ManagementObjectSearcher("root\\wmi", "SELECT * FROM " + className);
                foreach (ManagementObject obj in searcher.Get()) {
                    Console.WriteLine(className + " [Instance] found:");
                    foreach (var prop in obj.Properties) {
                        string pVal = prop.Value != null ? prop.Value.ToString() : "null";
                        if (prop.IsArray) {
                            var arr = prop.Value as Array;
                             if (arr != null) {
                                pVal = "[";
                                foreach (var item in arr) pVal += item + ",";
                                pVal = pVal.TrimEnd(',') + "]";
                            }
                        }
                        Console.WriteLine("  [Prop] " + prop.Name + " = " + pVal);
                    }
                }
                
                // List Methods (Must use ManagementClass)
                var mgmtClass = new ManagementClass("root\\wmi", className, null);
                Console.WriteLine(className + " [Class] Methods:");
                foreach (MethodData method in mgmtClass.Methods) {
                    Console.WriteLine("  [Method] " + method.Name);
                    if (method.InParameters != null) {
                        foreach (PropertyData param in method.InParameters.Properties)
                            Console.WriteLine("    [In] " + param.Name + " (" + param.Type + ")");
                    }
                    if (method.OutParameters != null) {
                         foreach (PropertyData param in method.OutParameters.Properties)
                            Console.WriteLine("    [Out] " + param.Name + " (" + param.Type + ")");
                    }
                }
            } catch (Exception ex) { Console.WriteLine(className + " Error: " + ex.Message); }
        }
    }
}
