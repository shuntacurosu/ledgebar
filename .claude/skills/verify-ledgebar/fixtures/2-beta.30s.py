# <xbar.var>number(VAR_N=22): The number shown after BETA.</xbar.var>
import os

print(f"BETA {os.environ['VAR_N']}")
print("---")
print("Submenu")
print("--Child one")
print("--Child two")
print("Disabled item | disabled=true")
