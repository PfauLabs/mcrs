"""The injector of ../translation-772/inject-log.py, which also logs the packet player_input."""
import importlib.util
import os

spec = importlib.util.spec_from_file_location("log", os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "translation-772", "inject-log.py"))
log = importlib.util.module_from_spec(spec)
spec.loader.exec_module(log)
log.QUIET.discard("player_input")
log.main()
