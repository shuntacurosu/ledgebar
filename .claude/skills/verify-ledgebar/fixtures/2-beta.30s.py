# <xbar.var>number(VAR_N=22): The number shown after BETA.</xbar.var>
# <xbar.var>string(VAR_WORD="hello"): A word for the Vars line.</xbar.var>
# <xbar.var>boolean(VAR_FLAG=true): A flag for the Vars line.</xbar.var>
# <xbar.var>select(VAR_SIZE="normal"): A size for the Vars line. [small, normal, big]</xbar.var>
import os

ORANGE_CIRCLE_32PX_144DPI = "iVBORw0KGgoAAAANSUhEUgAAACAAAAAgCAYAAABzenr0AAAACXBIWXMAABYlAAAWJQFJUiTwAAAAZUlEQVR42u3XQQoAIAhEUe9Pd7YDRFKZOtEErf9blYq8drSJWrckGoo5jbsR3rALcju+hYiKLyNKAdFxE5EVnyL+BmTHBwQBBBBQDuBLCAEo/445EcEMpRBjOcRiArOaQSynkacDjnMaYqWFiCsAAAAASUVORK5CYII="
BLACK_TRIANGLE_32PX_144DPI = "iVBORw0KGgoAAAANSUhEUgAAACAAAAAgCAYAAABzenr0AAAACXBIWXMAABYlAAAWJQFJUiTwAAAAVUlEQVR42uXOOQ4AIAzEQP7/adNQISFuyCaWpndK4lHEHKASa4CGGAN0+B5gkM8BJvkaYJGPATZpD3CI5gCHaQ1wicYAl9ke4BGbAzxma4BPbAzwUwZGIP4QA62YlwAAAABJRU5ErkJggg=="

print(f"BETA {os.environ['VAR_N']} | font=Menlo size=18")
print("---")
print(f"Vars: {os.environ.get('VAR_WORD')} {os.environ.get('VAR_FLAG')} {os.environ.get('VAR_SIZE')}")
print("Submenu")
print("--Child one")
print("--Child two")
print("Disabled item | disabled=true")
print("Emoji :zap: item")
print("Literal :zap: item | emojize=false")
print("Red item | color=red")
print("Teal item | color=teal")
print("Backgrounds \033[41m red \033[0m \033[48;5;22;97m green \033[0m")
print("Hidden item | dropdown=false")
print("ANSI \033[31mred\033[0m \033[1;32mbold green\033[0m \033[4munder\033[0m \033[38;5;208morange\033[0m")
print("Mono big item | font=Menlo size=18")
print("Small item | size=9")
print(f"Picture item | image={ORANGE_CIRCLE_32PX_144DPI}")
print(f"Template item | templateImage={BLACK_TRIANGLE_32PX_144DPI}")
