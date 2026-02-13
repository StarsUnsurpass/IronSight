@echo off
echo Attempting to run SensorReader.exe as Administrator...
powershell -Command "Start-Process -FilePath '.\SensorReader.exe' -Verb RunAs -Wait"
echo.
echo If a window opened and closed, check if 'tree.json' or output was generated.
echo To see the output, we will run it in a new window that stays open.
powershell -Command "Start-Process -FilePath 'cmd.exe' -ArgumentList '/k %~dp0SensorReader.exe' -Verb RunAs"
pause
