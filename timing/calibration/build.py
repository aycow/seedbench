"""Build only. No flashing commands or hardware backend."""
from pathlib import Path
import os,subprocess,shutil,sys
root=Path(__file__).resolve().parents[2]
os.environ["PATH"]=str(root/".deps/gcc-arm-none-eabi-10-2020-q4-major/bin")+os.pathsep+os.environ["PATH"]
if os.name=="nt" and shutil.which("git"):
    os.environ["PATH"]=str(Path(shutil.which("git")).parents[1]/"usr/bin")+os.pathsep+os.environ["PATH"]
for label,flags in [("base",""),("uncached","-DCACHE_OFF"),("audio","-DAUDIO_TEST -DGPIO_MARKER")]:
    path=root/"out/m22"/label
    path.mkdir(exist_ok=True,parents=True)
    subprocess.run(["make","-s","-j1","BUILD_DIR=../../out/m22/"+label,"EXPERIMENT="+flags],cwd=root/"timing/calibration",check=True)
for level in ("O0","O3"):
    path=root/"out/m22"/("unity"+level)
    path.mkdir(exist_ok=True,parents=True)
    subprocess.run(["make","-s","-j1","BUILD_DIR=../out/m22/"+path.name,"OPT=-"+level],cwd=root/"firmware",check=True)
