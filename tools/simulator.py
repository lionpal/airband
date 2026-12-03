"""An iPhone simulator of a suite's own: made only with room to spare on the Mac's disk, Spotlight inside it
turned off the moment it boots, the disk watched while it runs, and shut down and deleted however the suite ends.

Spotlight inside a simulator has more than once grown its index by many gigabytes in minutes and nearly filled
the Mac's disk. Nothing here needs it, so its services are turned off inside the simulator; and if the disk runs
low anyway, the simulator is shut down at once and the suite fails saying so.

    from simulator import Simulator
    sim = Simulator(suite, device_type, runtime)   # stops the suite when there is not ROOM_GB free
    sim.boot()                                     # Spotlight off, the disk watched
    ...
    suite.check("the Mac's disk kept its floor", not sim.low.is_set())
"""
import json, os, shutil, subprocess, threading

from harness import Stop

# what must be free on the Mac's disk before a simulator is made, and the floor below which it is shut down, in GB
ROOM_GB = 12
FLOOR_GB = 8
# Spotlight's services in an iOS simulator (its runtime's LaunchDaemons): the index, its search, the file indexer
# and what learns from them. Turned off for good in each simulator a suite makes.
SPOTLIGHT = ("com.apple.corespotlightservice", "com.apple.fileindexerd", "com.apple.searchd", "com.apple.searchtoold", "com.apple.spotlightknowledged", "com.apple.spotlightknowledged.updater")


def free_gb(path="/"):
    return shutil.disk_usage(path).free / 1e9


def simctl(*args, check=False):
    return subprocess.run(["xcrun", "simctl", *args], capture_output=True, text=True, check=check)


def newest_ios():
    """The newest iOS runtime this Xcode has, as `simctl list runtimes` gives it, or None."""
    runtimes = [r for r in json.loads(simctl("list", "runtimes", "-j", check=True).stdout)["runtimes"] if r["platform"] == "iOS" and r["isAvailable"]]
    return max(runtimes, key=lambda r: tuple(int(p) for p in r["version"].split(".")), default=None)


class Simulator:
    """`image`: an APFS disk image (made at that path when there is none, and kept from run to run) the
    simulator's data is kept in, off the Mac's own disk."""

    def __init__(self, suite, device_type, runtime, name="airband-e2e", image=None):
        self.suite = suite
        self.low = threading.Event()
        self._ended = threading.Event()
        if free_gb() < ROOM_GB:
            raise Stop(f"the Mac's disk has {ROOM_GB} GB free before a simulator is made (it has {free_gb():.1f} GB)")
        self.udid = simctl("create", f"{name}-{os.urandom(4).hex()}", device_type, runtime, check=True).stdout.strip()
        self.data = os.path.expanduser(f"~/Library/Developer/CoreSimulator/Devices/{self.udid}/data")
        self._kept = None
        if image:
            # attached before the simulator's end is registered, so it is detached after the simulator is gone
            if not os.path.isdir(image):
                subprocess.run(["hdiutil", "create", "-size", "60g", "-type", "SPARSEBUNDLE", "-fs", "APFS", "-volname", "airband-e2e-sims", image], check=True, capture_output=True)
            mounted = suite.folder("sims")
            subprocess.run(["hdiutil", "attach", "-nobrowse", "-mountpoint", mounted, image], check=True, capture_output=True)
            suite.on_end(lambda: subprocess.run(["hdiutil", "detach", mounted], capture_output=True))
        # ended last of all it started, whatever happened: shut down, then deleted
        suite.on_end(self.end)
        if image:
            # xcodebuild reaches only simulators in the usual set, so the device stays listed there and its data
            # folder points into the image
            self._kept = os.path.join(mounted, self.udid)
            shutil.move(self.data, self._kept)
            os.symlink(self._kept, self.data)

    def boot(self):
        simctl("boot", self.udid, check=True)
        # booted all the way, so every service it starts at boot is loaded and can be taken out
        simctl("bootstatus", self.udid, "-b")
        threading.Thread(target=self._watch, daemon=True).start()
        still = self.quiet_spotlight()
        print(f"  Spotlight in the simulator: {'off' if not still else 'still running: ' + ', '.join(still)}", flush=True)
        self.suite.check("Spotlight is off in the simulator", not still, still)
        return self

    def quiet_spotlight(self):
        """Turn each Spotlight service off inside the simulator (disabled, so it stays off, and its running copy
        taken out); the ones still loaded afterwards."""
        for label in SPOTLIGHT:
            simctl("spawn", self.udid, "launchctl", "disable", f"system/{label}")
            simctl("spawn", self.udid, "launchctl", "bootout", f"system/{label}")
        return [label for label in SPOTLIGHT if simctl("spawn", self.udid, "launchctl", "print", f"system/{label}").returncode == 0]

    def data_gb(self):
        """How much the simulator's own data folder holds now, in GB."""
        total = 0
        for root, _, files in os.walk(self.data):
            for f in files:
                try:
                    total += os.lstat(os.path.join(root, f)).st_blocks * 512
                except OSError:
                    pass
        return total / 1e9

    def _watch(self):
        while not self._ended.wait(5):
            if free_gb() < FLOOR_GB:
                print(f"  STOPPED: the Mac's disk is down to {free_gb():.1f} GB free (the floor is {FLOOR_GB} GB): the simulator is shut down, and the run fails", flush=True)
                simctl("shutdown", self.udid)
                self.low.set()
                return

    def end(self):
        self._ended.set()
        simctl("shutdown", self.udid)
        simctl("delete", self.udid)
        if self._kept:
            shutil.rmtree(self._kept, ignore_errors=True)
