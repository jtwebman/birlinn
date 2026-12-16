"""Optional machine-wide power readings for the Windows motion comparison."""
import ctypes as c
from ctypes import wintypes as w
import os
from pathlib import Path


def check(status):
    if status:
        raise RuntimeError(f"Power sensor returned {status:#x}")


class EnergyMeter:
    """Windows Energy Meter cumulative package energy in picowatt-hours."""

    class Value(c.Structure):
        _fields_ = [("status", w.DWORD), ("energy", c.c_longlong)]

    def __init__(self, channel):
        self.pdh = c.WinDLL("pdh")
        self.query, self.counter = w.HANDLE(), w.HANDLE()
        check(self.pdh.PdhOpenQueryW(None, 0, c.byref(self.query)))
        try:
            path = rf"\Energy Meter({channel})\Energy"
            check(self.pdh.PdhAddEnglishCounterW(self.query, path, 0, c.byref(self.counter)))
        except Exception:
            self.close()
            raise

    def read(self):
        check(self.pdh.PdhCollectQueryData(self.query))
        value = self.Value()
        # PDH_FMT_LARGE returns a signed 64-bit counter.
        check(self.pdh.PdhGetFormattedCounterValue(self.counter, 0x400, None, c.byref(value)))
        if value.status not in (0, 1):
            raise RuntimeError("Invalid Energy Meter sample")
        return value.energy

    def close(self):
        self.pdh.PdhCloseQuery(self.query)


class NvidiaBoard:
    """Read the selected adapter via the driver's NVML library."""

    def __init__(self, pci):
        self.nvml = c.WinDLL(str(Path(os.environ["SystemRoot"]) / "System32/nvml.dll"))
        check(self.nvml.nvmlInit_v2())
        self.device = c.c_void_p()
        try:
            check(self.nvml.nvmlDeviceGetHandleByPciBusId_v2(pci.encode("ascii"), c.byref(self.device)))
        except Exception:
            self.close()
            raise

    def read(self):
        milliwatts = c.c_uint()
        check(self.nvml.nvmlDeviceGetPowerUsage(self.device, c.byref(milliwatts)))
        return milliwatts.value / 1000

    def close(self):
        self.nvml.nvmlShutdown()
