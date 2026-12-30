import importlib.util
import os

spec = importlib.util.spec_from_file_location("inject", os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "translation-776", "inject.py"))
inject = importlib.util.module_from_spec(spec)
spec.loader.exec_module(inject)


class Proxy(inject.Proxy):
    def send_client(self, frame):
        if self.state["clientbound"] == "play":
            packet = inject.bot.read_varint(frame, 0)[0]
            if self.table["play/clientbound"][packet] == "minecraft:login":
                frame = frame[:-2] + b"\x01" + frame[-1:]
        super().send_client(frame)


inject.Proxy = Proxy
inject.main()
