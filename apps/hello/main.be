# Hello, blueberry-os.
# The OS calls on_start() when the package is launched.

def on_start()
  ui.title("Hello")
  ui.label("blueberry-os on XIAO ESP32-S3")
  ui.button("Tap me", "on_tap")
end

def on_tap()
  sys.log("hello from Berry")
  ui.toast("Hello!", 2)
end
