#Requires AutoHotkey v2.0
#SingleInstance Force
; A line in the corner that goes away by itself.
text := EnvGet("UMODO_IN_TEXT")
seconds := EnvGet("UMODO_IN_SECONDS")
TrayTip text != "" ? text : "Time to stand up", "Break"
Sleep (seconds != "" ? seconds : 6) * 1000
