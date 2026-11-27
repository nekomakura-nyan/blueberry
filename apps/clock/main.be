# A minimal clock package. The OS calls on_start() on launch and on_tick()
# periodically. `time.now()` is a Unix timestamp; formatting will move into a
# native time module in a later phase.

def on_start()
  ui.title("Clock")
  ui.label(str(time.now()))
  ui.button("Refresh", "on_refresh")
end

def on_refresh()
  ui.clear()
  ui.title("Clock")
  ui.label(str(time.now()))
  ui.button("Refresh", "on_refresh")
end
