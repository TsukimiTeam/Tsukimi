"""Local interactive helper: validate non-secret config without invoking VMware."""
from pathlib import Path
import sys
from host import config

config(Path(sys.argv[1]))
print('Selected VM path, name and UUID verified; no credentials accessed.')
