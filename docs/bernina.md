# Sending to a BERNINA over the USB cable

On Windows, ZigZag can open a design straight on a BERNINA B 590, over its USB cable. No USB stick, and ARTlink doesn't have to be open.

It needs one free piece of BERNINA's own software on the PC: the **Universal Communication Server**, a small Windows service that passes messages between programs and the machine. It's installed together with BERNINA ARTlink 9.

> Only the B 590 has been tried, on Windows 11: a small design was sent and opened on its screen. Sending from the finished app, designs over 20,000 bytes, and sewing a design sent this way haven't been tried yet. Other BERNINA machines may not work.
> ZigZag is not made or endorsed by BERNINA.

## 1. Install BERNINA's software

1. Download ARTlink 9 from BERNINA (853 MB):
   <https://cdn.bernina.com/download/BERNINA_Embroidery_Software_V9/BERNINAEmbroiderySoftware_ARTLink_V9.0.2_Aug2021.zip>
2. Right-click the zip file, choose **Extract All**, and open the folder it makes.
3. Run `BERNINAEmbroiderySoftware_ARTLink_V9.0.2_Aug2021.exe` and follow the steps. Windows asks for administrator approval.
4. Restart the PC if the installer asks you to.

**Do I need a BERNINA account?** The download link works without signing in. ARTlink itself may ask you to sign in when you open it, but ZigZag doesn't use ARTlink, only the service, and we found no sign-in in the service. (The PC this was tried on did have an account, so installing without one is not tested.)

<details>
<summary>Check the download (optional)</summary>

The installer is signed by *Wilcom International Pty Limited*, who make BERNINA's embroidery software. The zip we used had this SHA-256:

`4A22B1B0075932F044D9DF13A66537E0415733F9FFFA5432A5F57E69B2B6BA1D`

In PowerShell: `Get-FileHash .\BERNINAEmbroiderySoftware_ARTLink_V9.0.2_Aug2021.zip`. BERNINA may replace the file, so a different value isn't proof of a problem.

</details>

## 2. Check that the service is running

1. Press the Windows key, type **Services** and open it.
2. Find **Universal Communication Server**. Its status should be **Running** and its startup type **Automatic**.
3. If it isn't running, right-click it and choose **Start**.

## 3. Connect the machine

1. Connect the machine to the PC with a USB cable (the square USB B plug goes in the machine).
2. Switch the machine on. Windows uses its built-in driver, so there is no driver to install.
3. Close ARTlink, because only one program can use the connection at a time.

## 4. Send a design

1. On the machine, go to embroidery mode and open the screen that shows the **folders with designs**. On other screens it may refuse the design.
2. In ZigZag, choose **BERNINA B 590** as your machine: **Machine** in the Document panel, under BERNINA.
3. Choose **File › Send to Machine…** (or the toolbar's Send button), then click **Send Design** beside the machine. ZigZag doesn't contact the machine before that, so the window doesn't say whether it's connected.
4. The design opens on the machine's screen. Check its size and colors before you sew.

The design is sent as an EXP file with its thread colors. Its name on the machine can have unaccented letters, digits, - and _, at most 24 characters. ZigZag changes a name that has anything else (`Blå rose` becomes `Blaa-rose`), and shows the new one beside the machine.

It sends one design at a time, with up to 120,000 stitches and 128 color blocks. Those are the lower of the limits BERNINA's software uses for its machines. The B 590's own aren't known.

### On the command line

```sh
zigzag bernina status                      # is the machine ready? Sends nothing
zigzag bernina send logo.svg               # an SVG, a machine file or an image
zigzag bernina send logo.svg --name logo2  # under another name
zigzag bernina send logo.svg --dry-run     # say what would be sent, without connecting
```

An `.exp` is sent as it is, with the `.inf` beside it for its thread colors.

## If it doesn't work

| ZigZag says | What to do |
|---|---|
| Can't reach the machine. | Check that the machine is on, its cable, and that the service is running (step 2). |
| The machine doesn't answer. | Close ARTlink and other BERNINA programs. If that doesn't help, restart the service, then switch the machine off and on. |
| The machine doesn't take designs on the screen it's showing. | Open the screen that shows the folders with designs and send again. (This is the machine's code 25.) |
| The machine is set to sewing. | Switch it to embroidery. |
| The machine is busy. | Wait until it's done, or stop what it's doing. |
| There's already a design called … on the machine | Change **Name on the machine**, where ZigZag suggests one such as `logo-2`, and click **Send Design** again. ZigZag doesn't replace designs. |
| The design may or may not have arrived | The connection was lost, or no answer came, after sending began. Look for the design on the machine before you send it again. ZigZag never sends it again by itself. |
| The machine couldn't save the design (code …) | Its memory may be full. Make room on it and try again. |
| The design has … stitches (or color blocks), more than … | Split it into smaller designs. |

Any other refusal shows the machine's code. [What the codes mean](machines.md#bernina-b-590-over-usb).

If nothing helps, use **File › Export** and carry the design over on a USB stick.

## Good to know

- The service accepts connections from the network without a password. Windows Firewall normally blocks that from other computers, so don't add an exception for it. ZigZag itself only connects to the service on the same PC.
- ARTlink and the service belong to BERNINA and have their own license terms. They are not included with ZigZag: please get them from BERNINA's link above.
