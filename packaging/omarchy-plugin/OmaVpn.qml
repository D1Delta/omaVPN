import Quickshell
import Quickshell.Io
import Quickshell.Wayland
import QtQuick
import qs.Commons
import qs.Ui

Item {
  id: root

  property string omarchyPath: Quickshell.env("OMARCHY_PATH")
  property bool opened: false
  property int activeTab: 0 // 0=Главная, 1=Серверы, 2=Подписки, 3=Логи, 4=Настройки
  property string filterText: ""
  property bool inputDialogOpen: false
  property string inputDialogText: ""

  // Matches omarchy.clipboard surface & sizing contract 1:1
  property color background: Color.menu.background
  property color foreground: Color.menu.text
  property color border: Color.menu.border
  property var borderSpec: Border.surfaceSpec("menu", "border", border, Math.max(1, Style.space(2)))
  property color scrim: Color.menu.scrim
  property color selectedBackground: Color.menu.selectedBackground
  property color selectedText: Color.menu.selectedText
  readonly property int cornerRadius: Style.cornerRadius
  property string fontFamily: Style.font.menuFamily
  property int contentMargin: Style.spacing.panelPadding
  property int headerHeight: Math.max(Style.space(36), Style.font.title + Style.spacing.controlPaddingY * 2)
  property int contentSpacing: Style.spacing.md
  property int cardWidth: Math.min(Style.space(875), panel.width - Style.gapsOut * 2)
  property int cardHeight: Math.min(Style.space(600), panel.height - Style.gapsOut * 2)
  property int rowHeight: Math.max(Style.space(48), Style.font.body + Style.font.caption + Style.spacing.rowPaddingX * 2)

  // Live VPN state populated by `omavpn shell-api`
  property bool daemonReachable: true
  property bool vpnRunning: false
  property bool busy: false
  property string busyText: ""
  property string activeProfileId: ""
  property string activeProfileName: ""
  property string activeEngine: ""
  property double startedAtEpoch: 0
  property int uptimeSecs: 0
  property string selectedProfileId: ""
  property string selectedProfileName: ""
  property string selectedProfileProto: ""
  property int selectedProfilePing: -999
  property string runMode: "TUN (System)"
  property string coreEngine: "Auto"
  property string routingPreset: "Global"
  property bool ipv6Enabled: false
  property string tunInterface: "omavpn0 (MTU 9000)"
  property int mixedPort: 10808
  property string remoteDns: "https://1.1.1.1/dns-query"
  property string statusMessage: "Готово"
  property var profilesList: []
  property var subscriptionsList: []
  property var logsList: []

  readonly property var tabTitles: ["1 Главная", "2 Серверы", "3 Подписки", "4 Логи", "5 Настройки"]

  function open(payloadJson) {
    root.opened = true
    root.filterText = ""
    root.inputDialogOpen = false
    root.refreshState()
    Qt.callLater(function() { keyCatcher.forceActiveFocus() })
  }

  function close() {
    root.inputDialogOpen = false
    root.opened = false
  }

  function toggle() {
    if (root.opened) root.close()
    else root.open("{}")
  }

  function formatUptime(secs) {
    var s = Math.max(0, Math.floor(secs))
    var h = Math.floor(s / 3600)
    var m = Math.floor((s % 3600) / 60)
    var rem = s % 60
    var hh = h < 10 ? "0" + h : "" + h
    var mm = m < 10 ? "0" + m : "" + m
    var ss = rem < 10 ? "0" + rem : "" + rem
    return hh + ":" + mm + ":" + ss
  }

  function updateUptimeCounter() {
    if (root.vpnRunning && root.startedAtEpoch > 0) {
      var nowSec = Math.floor(Date.now() / 1000)
      root.uptimeSecs = Math.max(0, nowSec - root.startedAtEpoch)
    } else {
      root.uptimeSecs = 0
    }
  }

  function formatPing(ms) {
    if (ms === undefined || ms === null || ms === -999) return "— ms"
    if (ms < 0) return "timeout"
    return ms + " ms"
  }

  function pingColor(ms) {
    if (ms === undefined || ms === null || ms === -999) return Util.alpha(root.foreground, 0.5)
    if (ms < 0) return Color.urgent
    if (ms < 150) return "#34d399"
    if (ms < 350) return "#fbbf24"
    return Color.urgent
  }

  function filteredProfiles() {
    var q = String(root.filterText || "").trim().toLowerCase()
    var out = []
    for (var i = 0; i < root.profilesList.length; i++) {
      var p = root.profilesList[i]
      if (!q || String(p.name || "").toLowerCase().indexOf(q) !== -1
          || String(p.endpoint || "").toLowerCase().indexOf(q) !== -1
          || String(p.protocol || "").toLowerCase().indexOf(q) !== -1) {
        out.push(p)
      }
    }
    return out
  }

  function applyStateJson(raw) {
    var text = String(raw || "").trim()
    if (!text) return
    try {
      var st = JSON.parse(text)
      root.daemonReachable = st.reachable === true
      root.vpnRunning = st.running === true
      root.activeProfileId = String(st.active_profile_id || "")
      root.activeProfileName = String(st.active_profile_name || "")
      root.activeEngine = String(st.active_engine || "")
      root.startedAtEpoch = Number(st.started_at_epoch || 0)
      root.selectedProfileId = String(st.selected_profile_id || "")
      root.selectedProfileName = String(st.selected_profile_name || "")
      root.selectedProfileProto = String(st.selected_profile_proto || "")
      root.selectedProfilePing = Number(st.selected_profile_ping !== undefined ? st.selected_profile_ping : -999)
      root.runMode = String(st.mode || "TUN (System)")
      root.coreEngine = String(st.engine || "Auto")
      root.routingPreset = String(st.routing || "Global")
      root.ipv6Enabled = st.ipv6_enabled === true
      root.tunInterface = String(st.tun_interface || "omavpn0")
      root.mixedPort = Number(st.mixed_port || 10808)
      root.remoteDns = String(st.remote_dns || "")
      if (st.message && String(st.message).length > 0) {
        root.statusMessage = String(st.message)
      }
      root.profilesList = Array.isArray(st.profiles) ? st.profiles : []
      root.subscriptionsList = Array.isArray(st.subscriptions) ? st.subscriptions : []
      root.logsList = Array.isArray(st.logs) ? st.logs : []
      root.updateUptimeCounter()
    } catch (e) {
      console.warn("omaVPN failed to parse shell-api JSON:", e)
    }
  }

  function refreshState() {
    if (apiProc.running) return
    apiProc.command = ["/usr/bin/omavpn", "shell-api", "state"]
    apiProc.running = true
  }

  function runAction(args, busyLabel) {
    if (apiProc.running) return
    if (busyLabel) {
      root.busy = true
      root.busyText = busyLabel
      root.statusMessage = busyLabel
    }
    var cmd = ["/usr/bin/omavpn", "shell-api"]
    for (var i = 0; i < args.length; i++) cmd.push(String(args[i]))
    apiProc.command = cmd
    apiProc.running = true
  }

  Process {
    id: apiProc
    onExited: {
      root.busy = false
      root.busyText = ""
    }
    stdout: StdioCollector {
      waitForEnd: true
      onStreamFinished: root.applyStateJson(text)
    }
  }

  Timer {
    id: pollTimer
    interval: 1000
    repeat: true
    running: root.opened
    onTriggered: {
      root.updateUptimeCounter()
      if (!apiProc.running) root.refreshState()
    }
  }

  Component.onCompleted: root.refreshState()

  PanelWindow {
    id: panel
    visible: root.opened
    anchors { top: true; bottom: true; left: true; right: true }
    color: "transparent"
    // Share omarchy-clipboard layer namespace so Hyprland applies the exact same instant overlay layer rules
    WlrLayershell.namespace: "omarchy-clipboard"
    WlrLayershell.layer: WlrLayer.Overlay
    WlrLayershell.keyboardFocus: WlrKeyboardFocus.Exclusive
    exclusionMode: ExclusionMode.Ignore

    Rectangle {
      anchors.fill: parent
      color: root.scrim
    }

    MouseArea {
      anchors.fill: parent
      onClicked: root.close()
    }

    BorderSurface {
      id: card
      width: root.cardWidth
      height: root.cardHeight
      radius: root.cornerRadius
      anchors.centerIn: parent
      color: root.background
      borderSpec: root.borderSpec
      padding: root.contentMargin

      MouseArea { anchors.fill: parent; onClicked: {} }

      Item {
        id: keyCatcher
        anchors.fill: parent
        focus: true

        Keys.priority: Keys.BeforeItem
        Keys.onPressed: function(event) {
          if (root.inputDialogOpen) {
            if (event.key === Qt.Key_Escape) {
              root.inputDialogOpen = false
              event.accepted = true
            } else if (event.key === Qt.Key_Return || event.key === Qt.Key_Enter) {
              var val = String(root.inputDialogText || "").trim()
              root.inputDialogOpen = false
              if (val.length > 0) root.runAction(["import", val], "Импортируем ссылку / подписку...")
              event.accepted = true
            } else if (event.key === Qt.Key_Backspace) {
              root.inputDialogText = root.inputDialogText.slice(0, -1)
              event.accepted = true
            } else if ((event.modifiers & Qt.ControlModifier) && event.key === Qt.Key_V) {
              root.inputDialogOpen = false
              root.runAction(["import-clipboard"], "Импорт из буфера обмена...")
              event.accepted = true
            } else if (event.text && event.text.length >= 1 && event.text.charCodeAt(0) >= 32) {
              root.inputDialogText += event.text
              event.accepted = true
            }
            return
          }

          if (event.key === Qt.Key_Escape) {
            if (root.activeTab === 1 && root.filterText.length > 0) {
              root.filterText = ""
            } else {
              root.close()
            }
            event.accepted = true
          } else if (event.key === Qt.Key_Tab) {
            root.activeTab = (root.activeTab + 1) % 5
            event.accepted = true
          } else if (event.key === Qt.Key_Backtab) {
            root.activeTab = (root.activeTab + 4) % 5
            event.accepted = true
          } else if (event.key === Qt.Key_1 && root.filterText.length === 0) {
            root.activeTab = 0; event.accepted = true
          } else if (event.key === Qt.Key_2 && root.filterText.length === 0) {
            root.activeTab = 1; event.accepted = true
          } else if (event.key === Qt.Key_3 && root.filterText.length === 0) {
            root.activeTab = 2; event.accepted = true
          } else if (event.key === Qt.Key_4 && root.filterText.length === 0) {
            root.activeTab = 3; event.accepted = true
          } else if (event.key === Qt.Key_5 && root.filterText.length === 0) {
            root.activeTab = 4; event.accepted = true
          } else if ((event.key === Qt.Key_Space || event.key === Qt.Key_Return || event.key === Qt.Key_Enter) && root.activeTab === 0) {
            root.runAction(["toggle"], root.vpnRunning ? "Отключение туннеля..." : "Запуск туннеля...")
            event.accepted = true
          } else if ((event.key === Qt.Key_Left || event.key === Qt.Key_Up) && root.activeTab === 0) {
            root.runAction(["select-delta", "-1"])
            event.accepted = true
          } else if ((event.key === Qt.Key_Right || event.key === Qt.Key_Down) && root.activeTab === 0) {
            root.runAction(["select-delta", "1"])
            event.accepted = true
          } else if (event.key === Qt.Key_P && (root.activeTab === 0 || root.activeTab === 1) && root.filterText.length === 0) {
            root.runAction(["ping"], "Измеряем задержку серверов...")
            event.accepted = true
          } else if (root.activeTab === 1 && event.key === Qt.Key_Backspace && root.filterText.length > 0) {
            root.filterText = root.filterText.slice(0, -1)
            event.accepted = true
          } else if (root.activeTab === 1 && event.text && event.text.length === 1 && event.text.charCodeAt(0) >= 32 && event.text.charCodeAt(0) !== 127) {
            root.filterText += event.text
            event.accepted = true
          }
        }
      }

      Column {
        anchors.fill: parent
        anchors.topMargin: card.contentTopInset
        anchors.rightMargin: card.contentRightInset
        anchors.bottomMargin: card.contentBottomInset
        anchors.leftMargin: card.contentLeftInset
        spacing: root.contentSpacing

        // ==================== TOP BAR (Logo + Tabs + Status Badge) ====================
        Item {
          width: parent.width
          height: root.headerHeight

          Row {
            anchors.left: parent.left
            anchors.verticalCenter: parent.verticalCenter
            spacing: Style.space(8)

            Text {
              text: "◈ omaVPN"
              color: Color.accent
              font.family: root.fontFamily
              font.pixelSize: Style.font.heading
              font.bold: true
              anchors.verticalCenter: parent.verticalCenter
            }

            Item { width: Style.space(8); height: 1 }

            Repeater {
              model: root.tabTitles.length

              delegate: Rectangle {
                id: tabPill
                required property int index
                readonly property bool isCurrent: root.activeTab === index
                readonly property bool isHovered: tabMouse.containsMouse

                width: tabLabel.implicitWidth + Style.space(20)
                height: root.headerHeight - Style.space(4)
                radius: root.cornerRadius
                anchors.verticalCenter: parent.verticalCenter
                color: isCurrent
                  ? root.selectedBackground
                  : (isHovered ? Util.alpha(root.foreground, 0.10) : "transparent")
                border.width: isHovered && !isCurrent ? Math.max(1, Style.space(1)) : 0
                border.color: Color.accent

                Text {
                  id: tabLabel
                  anchors.centerIn: parent
                  text: root.tabTitles[tabPill.index]
                  color: tabPill.isCurrent ? root.selectedText : root.foreground
                  opacity: tabPill.isCurrent || tabPill.isHovered ? 1.0 : 0.72
                  font.family: root.fontFamily
                  font.pixelSize: Style.font.body
                  font.bold: tabPill.isCurrent
                }

                MouseArea {
                  id: tabMouse
                  anchors.fill: parent
                  hoverEnabled: true
                  cursorShape: Qt.PointingHandCursor
                  onClicked: root.activeTab = tabPill.index
                }
              }
            }
          }

          // Right status indicator pill
          Rectangle {
            anchors.right: parent.right
            anchors.verticalCenter: parent.verticalCenter
            width: statusRow.implicitWidth + Style.space(20)
            height: root.headerHeight - Style.space(6)
            radius: height / 2
            color: !root.daemonReachable
              ? Util.alpha(Color.urgent, 0.18)
              : (root.vpnRunning ? Qt.rgba(0.13, 0.77, 0.37, 0.18) : Util.alpha(root.foreground, 0.08))
            border.width: Math.max(1, Style.space(1))
            border.color: !root.daemonReachable
              ? Color.urgent
              : (root.vpnRunning ? "#34d399" : Util.alpha(root.border, 0.35))

            Row {
              id: statusRow
              anchors.centerIn: parent
              spacing: Style.space(6)

              Rectangle {
                width: Style.space(8)
                height: Style.space(8)
                radius: width / 2
                anchors.verticalCenter: parent.verticalCenter
                color: !root.daemonReachable
                  ? Color.urgent
                  : (root.vpnRunning ? "#34d399" : Util.alpha(root.foreground, 0.45))
              }

              Text {
                text: !root.daemonReachable
                  ? "ОФФЛАЙН"
                  : (root.vpnRunning ? "ЗАЩИЩЕНО" : "ОТКЛЮЧЕНО")
                color: !root.daemonReachable
                  ? Color.urgent
                  : (root.vpnRunning ? "#34d399" : root.foreground)
                font.family: root.fontFamily
                font.pixelSize: Style.font.caption
                font.bold: true
                anchors.verticalCenter: parent.verticalCenter
              }
            }
          }
        }

        // Subtle divider
        Rectangle {
          width: parent.width
          height: Style.normalBorderWidth
          color: Util.alpha(root.border, 0.25)
        }

        // ==================== BODY AREA ====================
        Item {
          width: parent.width
          height: parent.height - root.headerHeight - root.contentSpacing * 3 - Style.space(24)

          // -------------------- TAB 0: ГЛАВНАЯ (HERO CENTER BUTTON) --------------------
          Item {
            anchors.fill: parent
            visible: root.activeTab === 0

            Column {
              anchors.centerIn: parent
              width: parent.width
              spacing: Style.space(18)

              // 1. Status Headline & Uptime Timer above the button
              Column {
                anchors.horizontalCenter: parent.horizontalCenter
                spacing: Style.space(4)

                Text {
                  anchors.horizontalCenter: parent.horizontalCenter
                  text: !root.daemonReachable
                    ? "✖ Системный сервис omavpnd не запущен"
                    : (root.vpnRunning
                      ? ("● СОЕДИНЕНИЕ ЗАЩИЩЕНО   •   ⏱ " + root.formatUptime(root.uptimeSecs))
                      : "○ VPN ОТКЛЮЧЁН")
                  color: !root.daemonReachable
                    ? Color.urgent
                    : (root.vpnRunning ? "#34d399" : root.foreground)
                  font.family: root.fontFamily
                  font.pixelSize: Style.font.heading
                  font.bold: true
                }

                Text {
                  anchors.horizontalCenter: parent.horizontalCenter
                  text: root.vpnRunning
                    ? ("Активный узел: " + root.activeProfileName + "   •   Ядро: " + (root.activeEngine || root.coreEngine) + "   •   " + root.runMode)
                    : ("Режим: " + root.runMode + "   •   Ядро: " + root.coreEngine + "   •   Маршрут: " + root.routingPreset)
                  color: root.foreground
                  opacity: 0.65
                  font.family: root.fontFamily
                  font.pixelSize: Style.font.body
                }
              }

              // 2. THE BIG CENTER BUTTON (Hover -> Outline appears, Click -> Toggles VPN)
              Rectangle {
                id: bigCenterBtn
                readonly property bool isHovered: bigBtnMouse.containsMouse
                readonly property bool isPressed: bigBtnMouse.pressed

                width: Style.space(350)
                height: Style.space(185)
                radius: root.cornerRadius * 1.5
                anchors.horizontalCenter: parent.horizontalCenter
                scale: isPressed ? 0.985 : 1.0

                color: root.busy
                  ? Qt.rgba(0.95, 0.65, 0.15, isHovered ? 0.26 : 0.18)
                  : (root.vpnRunning
                    ? Qt.rgba(0.10, 0.65, 0.40, isHovered ? 0.30 : 0.20)
                    : (isHovered
                      ? Util.alpha(root.selectedBackground, 0.85)
                      : Util.alpha(root.foreground, 0.08)))

                // Outline ("обводка") appears ONLY when hovered with the mouse!
                border.width: isHovered ? Math.max(2, Style.space(3)) : 0
                border.color: root.busy
                  ? "#fbbf24"
                  : (root.vpnRunning ? "#34d399" : Color.accent)

                Behavior on border.width { NumberAnimation { duration: 110; easing.type: Easing.OutQuad } }
                Behavior on scale { NumberAnimation { duration: 80; easing.type: Easing.OutQuad } }

                Column {
                  anchors.centerIn: parent
                  spacing: Style.space(12)

                  // Circular Power Emblem inside the big button
                  Rectangle {
                    width: Style.space(62)
                    height: Style.space(62)
                    radius: width / 2
                    anchors.horizontalCenter: parent.horizontalCenter
                    color: root.vpnRunning
                      ? Qt.rgba(0.20, 0.83, 0.60, 0.22)
                      : Util.alpha(Color.accent, 0.16)
                    border.width: Math.max(2, Style.space(2))
                    border.color: root.busy
                      ? "#fbbf24"
                      : (root.vpnRunning ? "#34d399" : Color.accent)

                    Text {
                      anchors.centerIn: parent
                      text: root.busy ? "◌" : (root.vpnRunning ? "⏻" : "⏻")
                      color: root.busy
                        ? "#fbbf24"
                        : (root.vpnRunning ? "#34d399" : Color.accent)
                      font.family: root.fontFamily
                      font.pixelSize: Style.space(28)
                      font.bold: true
                    }
                  }

                  Text {
                    anchors.horizontalCenter: parent.horizontalCenter
                    text: root.busy
                      ? "П О Д О Ж Д И Т Е . . ."
                      : (root.vpnRunning
                        ? "О Т К Л Ю Ч И Т Ь"
                        : (root.profilesList.length === 0 ? "Д О Б А В И Т Ь   V P N" : "П О Д К Л Ю Ч И Т Ь"))
                    color: root.foreground
                    font.family: root.fontFamily
                    font.pixelSize: Style.font.heading
                    font.bold: true
                  }

                  Text {
                    anchors.horizontalCenter: parent.horizontalCenter
                    text: root.busy
                      ? root.busyText
                      : (root.vpnRunning
                        ? (bigCenterBtn.isHovered ? "Нажмите левой кнопкой мыши для отключения" : "Туннель активен • Наведите и нажмите")
                        : (bigCenterBtn.isHovered ? "Нажмите левой кнопкой мыши для запуска VPN" : "Наведите курсор и нажмите для защиты"))
                    color: root.vpnRunning ? "#6ee7b7" : root.foreground
                    opacity: bigCenterBtn.isHovered ? 0.95 : 0.68
                    font.family: root.fontFamily
                    font.pixelSize: Style.font.caption
                  }
                }

                MouseArea {
                  id: bigBtnMouse
                  anchors.fill: parent
                  hoverEnabled: true
                  cursorShape: Qt.PointingHandCursor
                  onClicked: {
                    if (root.profilesList.length === 0 && !root.vpnRunning) {
                      root.inputDialogText = ""
                      root.inputDialogOpen = true
                    } else {
                      root.runAction(["toggle"], root.vpnRunning ? "Отключение туннеля..." : "Подключение к серверу...")
                    }
                  }
                }
              }

              // 3. Selected Server Selector Bar (◀ | Server Card | ▶)
              Row {
                anchors.horizontalCenter: parent.horizontalCenter
                spacing: Style.space(10)

                // Prev Server Button [ ◀ ]
                Rectangle {
                  id: prevSrvBtn
                  width: Style.space(44)
                  height: Style.space(46)
                  radius: root.cornerRadius
                  color: prevMouse.containsMouse ? Util.alpha(root.selectedBackground, 0.8) : Util.alpha(root.foreground, 0.07)
                  border.width: prevMouse.containsMouse ? Math.max(1, Style.space(2)) : 0
                  border.color: Color.accent

                  Text {
                    anchors.centerIn: parent
                    text: "◀"
                    color: prevMouse.containsMouse ? root.selectedText : root.foreground
                    font.family: root.fontFamily
                    font.pixelSize: Style.font.title
                  }

                  MouseArea {
                    id: prevMouse
                    anchors.fill: parent
                    hoverEnabled: true
                    cursorShape: Qt.PointingHandCursor
                    onClicked: root.runAction(["select-delta", "-1"])
                  }
                }

                // Selected Server Card (Click to switch to Servers tab)
                Rectangle {
                  id: srvCardBtn
                  width: Style.space(390)
                  height: Style.space(46)
                  radius: root.cornerRadius
                  color: srvCardMouse.containsMouse ? Util.alpha(root.selectedBackground, 0.75) : Util.alpha(root.foreground, 0.07)
                  border.width: srvCardMouse.containsMouse ? Math.max(1, Style.space(2)) : 0
                  border.color: Color.accent

                  Row {
                    anchors.centerIn: parent
                    spacing: Style.space(10)

                    Text {
                      text: root.selectedProfileName
                        ? root.selectedProfileName
                        : "Нет серверов • Нажмите, чтобы добавить"
                      color: srvCardMouse.containsMouse ? root.selectedText : root.foreground
                      font.family: root.fontFamily
                      font.pixelSize: Style.font.title
                      font.bold: true
                    }

                    Text {
                      visible: root.selectedProfileProto.length > 0
                      text: "•  " + root.selectedProfileProto + "  •"
                      color: srvCardMouse.containsMouse ? root.selectedText : root.foreground
                      opacity: 0.65
                      font.family: root.fontFamily
                      font.pixelSize: Style.font.body
                    }

                    Text {
                      visible: root.selectedProfileName.length > 0
                      text: root.formatPing(root.selectedProfilePing)
                      color: root.pingColor(root.selectedProfilePing)
                      font.family: root.fontFamily
                      font.pixelSize: Style.font.body
                      font.bold: true
                    }
                  }

                  MouseArea {
                    id: srvCardMouse
                    anchors.fill: parent
                    hoverEnabled: true
                    cursorShape: Qt.PointingHandCursor
                    onClicked: {
                      if (root.profilesList.length === 0) {
                        root.inputDialogText = ""
                        root.inputDialogOpen = true
                      } else {
                        root.activeTab = 1
                      }
                    }
                  }
                }

                // Next Server Button [ ▶ ]
                Rectangle {
                  id: nextSrvBtn
                  width: Style.space(44)
                  height: Style.space(46)
                  radius: root.cornerRadius
                  color: nextMouse.containsMouse ? Util.alpha(root.selectedBackground, 0.8) : Util.alpha(root.foreground, 0.07)
                  border.width: nextMouse.containsMouse ? Math.max(1, Style.space(2)) : 0
                  border.color: Color.accent

                  Text {
                    anchors.centerIn: parent
                    text: "▶"
                    color: nextMouse.containsMouse ? root.selectedText : root.foreground
                    font.family: root.fontFamily
                    font.pixelSize: Style.font.title
                  }

                  MouseArea {
                    id: nextMouse
                    anchors.fill: parent
                    hoverEnabled: true
                    cursorShape: Qt.PointingHandCursor
                    onClicked: root.runAction(["select-delta", "1"])
                  }
                }
              }

              // 4. Quick Action Chips Row (all hover-outlined & clickable)
              Row {
                anchors.horizontalCenter: parent.horizontalCenter
                spacing: Style.space(10)

                Repeater {
                  model: [
                    { label: "✦ Пинг", action: "ping", busy: "Измеряем пинг серверов..." },
                    { label: "+ Из буфера", action: "import-clipboard", busy: "Импорт из буфера обмена..." },
                    { label: "+ Ссылка", action: "open-input", busy: "" },
                    { label: "⇄ " + root.runMode, action: "cycle-mode", busy: "" },
                    { label: "◈ Ядро: " + root.coreEngine, action: "cycle-engine", busy: "" }
                  ]

                  delegate: Rectangle {
                    id: chipRect
                    required property var modelData
                    readonly property bool isHovered: chipMouse.containsMouse

                    width: chipTxt.implicitWidth + Style.space(24)
                    height: Style.space(36)
                    radius: root.cornerRadius
                    color: isHovered ? Util.alpha(root.selectedBackground, 0.8) : Util.alpha(root.foreground, 0.07)
                    border.width: isHovered ? Math.max(1, Style.space(2)) : 0
                    border.color: Color.accent

                    Text {
                      id: chipTxt
                      anchors.centerIn: parent
                      text: chipRect.modelData.label
                      color: chipRect.isHovered ? root.selectedText : root.foreground
                      font.family: root.fontFamily
                      font.pixelSize: Style.font.body
                      font.bold: chipRect.isHovered
                    }

                    MouseArea {
                      id: chipMouse
                      anchors.fill: parent
                      hoverEnabled: true
                      cursorShape: Qt.PointingHandCursor
                      onClicked: {
                        if (chipRect.modelData.action === "open-input") {
                          root.inputDialogText = ""
                          root.inputDialogOpen = true
                        } else {
                          root.runAction([chipRect.modelData.action], chipRect.modelData.busy)
                        }
                      }
                    }
                  }
                }
              }
            }
          }

          // -------------------- TAB 1: СЕРВЕРЫ (Clipboard-style list) --------------------
          Column {
            anchors.fill: parent
            visible: root.activeTab === 1
            spacing: root.contentSpacing

            Row {
              width: parent.width
              height: root.headerHeight
              spacing: Style.space(10)

              Rectangle {
                width: parent.width - Style.space(290)
                height: parent.height
                radius: root.cornerRadius
                color: Util.alpha(root.foreground, 0.06)

                Text {
                  anchors.left: parent.left
                  anchors.leftMargin: Style.space(12)
                  anchors.right: parent.right
                  anchors.verticalCenter: parent.verticalCenter
                  text: root.filterText || "Поиск сервера (начните печатать)…"
                  color: root.foreground
                  opacity: root.filterText ? 1.0 : 0.55
                  font.family: root.fontFamily
                  font.pixelSize: Style.font.title
                  elide: Text.ElideRight
                }
              }

              Rectangle {
                width: Style.space(135)
                height: parent.height
                radius: root.cornerRadius
                color: pingBtnMouse.containsMouse ? root.selectedBackground : Util.alpha(root.foreground, 0.08)
                border.width: pingBtnMouse.containsMouse ? Math.max(1, Style.space(2)) : 0
                border.color: Color.accent

                Text {
                  anchors.centerIn: parent
                  text: "✦ Пинг всех"
                  color: pingBtnMouse.containsMouse ? root.selectedText : root.foreground
                  font.family: root.fontFamily
                  font.pixelSize: Style.font.body
                  font.bold: true
                }

                MouseArea {
                  id: pingBtnMouse
                  anchors.fill: parent
                  hoverEnabled: true
                  cursorShape: Qt.PointingHandCursor
                  onClicked: root.runAction(["ping"], "Измеряем задержку...")
                }
              }

              Rectangle {
                width: Style.space(135)
                height: parent.height
                radius: root.cornerRadius
                color: sortBtnMouse.containsMouse ? root.selectedBackground : Util.alpha(root.foreground, 0.08)
                border.width: sortBtnMouse.containsMouse ? Math.max(1, Style.space(2)) : 0
                border.color: Color.accent

                Text {
                  anchors.centerIn: parent
                  text: "⇅ По пингу"
                  color: sortBtnMouse.containsMouse ? root.selectedText : root.foreground
                  font.family: root.fontFamily
                  font.pixelSize: Style.font.body
                  font.bold: true
                }

                MouseArea {
                  id: sortBtnMouse
                  anchors.fill: parent
                  hoverEnabled: true
                  cursorShape: Qt.PointingHandCursor
                  onClicked: root.runAction(["sort"])
                }
              }
            }

            ListView {
              id: serverListView
              width: parent.width
              height: parent.height - root.headerHeight - root.contentSpacing
              clip: true
              spacing: Style.space(4)
              boundsBehavior: Flickable.StopAtBounds
              model: root.filteredProfiles()

              delegate: Rectangle {
                id: srvRow
                required property var modelData
                required property int index
                readonly property bool isSelected: modelData.selected === true
                readonly property bool isActive: modelData.active === true
                readonly property bool isHovered: srvRowMouse.containsMouse

                width: ListView.view.width
                height: root.rowHeight
                radius: root.cornerRadius
                color: isActive
                  ? Qt.rgba(0.10, 0.65, 0.40, 0.22)
                  : (isSelected || isHovered ? root.selectedBackground : Util.alpha(root.foreground, 0.04))
                border.width: isHovered ? Math.max(1, Style.space(2)) : 0
                border.color: isActive ? "#34d399" : Color.accent

                Row {
                  anchors.fill: parent
                  anchors.leftMargin: Style.space(14)
                  anchors.rightMargin: Style.space(14)
                  spacing: Style.space(12)

                  Text {
                    text: srvRow.isActive ? "●" : (srvRow.isSelected ? "◉" : "○")
                    color: srvRow.isActive ? "#34d399" : (srvRow.isSelected || srvRow.isHovered ? root.selectedText : root.foreground)
                    font.family: root.fontFamily
                    font.pixelSize: Style.font.title
                    anchors.verticalCenter: parent.verticalCenter
                  }

                  Text {
                    width: parent.width * 0.44
                    text: srvRow.modelData.name
                    color: srvRow.isSelected || srvRow.isHovered ? root.selectedText : root.foreground
                    font.family: root.fontFamily
                    font.pixelSize: Style.font.title
                    font.bold: srvRow.isActive || srvRow.isSelected
                    elide: Text.ElideRight
                    anchors.verticalCenter: parent.verticalCenter
                  }

                  Text {
                    width: Style.space(76)
                    text: srvRow.modelData.protocol
                    color: Color.accent
                    font.family: root.fontFamily
                    font.pixelSize: Style.font.body
                    font.bold: true
                    anchors.verticalCenter: parent.verticalCenter
                  }

                  Text {
                    width: parent.width * 0.28
                    text: srvRow.modelData.endpoint
                    color: srvRow.isSelected || srvRow.isHovered ? root.selectedText : root.foreground
                    opacity: 0.65
                    font.family: root.fontFamily
                    font.pixelSize: Style.font.body
                    elide: Text.ElideRight
                    anchors.verticalCenter: parent.verticalCenter
                  }

                  Text {
                    width: Style.space(75)
                    text: root.formatPing(srvRow.modelData.latency_ms)
                    color: root.pingColor(srvRow.modelData.latency_ms)
                    font.family: root.fontFamily
                    font.pixelSize: Style.font.body
                    font.bold: true
                    horizontalAlignment: Text.AlignRight
                    anchors.verticalCenter: parent.verticalCenter
                  }
                }

                MouseArea {
                  id: srvRowMouse
                  anchors.fill: parent
                  hoverEnabled: true
                  cursorShape: Qt.PointingHandCursor
                  onClicked: {
                    root.runAction(["connect", srvRow.modelData.id], "Подключение к " + srvRow.modelData.name + "...")
                    root.activeTab = 0
                  }
                }
              }
            }
          }

          // -------------------- TAB 2: ПОДПИСКИ --------------------
          Column {
            anchors.fill: parent
            visible: root.activeTab === 2
            spacing: root.contentSpacing

            Row {
              spacing: Style.space(10)
              height: root.headerHeight

              Repeater {
                model: [
                  { label: "+ Ввести URL подписки", act: "open-input", busy: "" },
                  { label: "+ Из буфера обмена", act: "import-clipboard", busy: "Импорт из буфера..." },
                  { label: "↻ Обновить все подписки", act: "update-subs", busy: "Обновляем подписки..." }
                ]

                delegate: Rectangle {
                  id: subActBtn
                  required property var modelData
                  width: subActTxt.implicitWidth + Style.space(24)
                  height: parent.height
                  radius: root.cornerRadius
                  color: subActMouse.containsMouse ? root.selectedBackground : Util.alpha(root.foreground, 0.08)
                  border.width: subActMouse.containsMouse ? Math.max(1, Style.space(2)) : 0
                  border.color: Color.accent

                  Text {
                    id: subActTxt
                    anchors.centerIn: parent
                    text: subActBtn.modelData.label
                    color: subActMouse.containsMouse ? root.selectedText : root.foreground
                    font.family: root.fontFamily
                    font.pixelSize: Style.font.body
                    font.bold: true
                  }

                  MouseArea {
                    id: subActMouse
                    anchors.fill: parent
                    hoverEnabled: true
                    cursorShape: Qt.PointingHandCursor
                    onClicked: {
                      if (subActBtn.modelData.act === "open-input") {
                        root.inputDialogText = ""
                        root.inputDialogOpen = true
                      } else {
                        root.runAction([subActBtn.modelData.act], subActBtn.modelData.busy)
                      }
                    }
                  }
                }
              }
            }

            ListView {
              width: parent.width
              height: parent.height - root.headerHeight - root.contentSpacing
              clip: true
              spacing: Style.space(6)
              model: root.subscriptionsList

              delegate: Rectangle {
                id: subRow
                required property var modelData
                width: ListView.view.width
                height: root.rowHeight
                radius: root.cornerRadius
                color: Util.alpha(root.foreground, 0.06)

                Row {
                  anchors.fill: parent
                  anchors.leftMargin: Style.space(14)
                  anchors.rightMargin: Style.space(14)
                  spacing: Style.space(12)

                  Text {
                    width: parent.width * 0.25
                    text: subRow.modelData.name
                    color: root.foreground
                    font.family: root.fontFamily
                    font.pixelSize: Style.font.title
                    font.bold: true
                    elide: Text.ElideRight
                    anchors.verticalCenter: parent.verticalCenter
                  }

                  Text {
                    width: parent.width * 0.45
                    text: subRow.modelData.url
                    color: root.foreground
                    opacity: 0.65
                    font.family: root.fontFamily
                    font.pixelSize: Style.font.body
                    elide: Text.ElideRight
                    anchors.verticalCenter: parent.verticalCenter
                  }

                  Text {
                    width: parent.width * 0.18
                    text: subRow.modelData.updated
                    color: root.foreground
                    opacity: 0.55
                    font.family: root.fontFamily
                    font.pixelSize: Style.font.caption
                    anchors.verticalCenter: parent.verticalCenter
                  }

                  Rectangle {
                    width: Style.space(34)
                    height: Style.space(34)
                    radius: root.cornerRadius
                    anchors.verticalCenter: parent.verticalCenter
                    color: delSubMouse.containsMouse ? Util.alpha(Color.urgent, 0.25) : "transparent"
                    border.width: delSubMouse.containsMouse ? 1 : 0
                    border.color: Color.urgent

                    Text {
                      anchors.centerIn: parent
                      text: "✕"
                      color: Color.urgent
                      font.family: root.fontFamily
                      font.pixelSize: Style.font.body
                    }

                    MouseArea {
                      id: delSubMouse
                      anchors.fill: parent
                      hoverEnabled: true
                      cursorShape: Qt.PointingHandCursor
                      onClicked: root.runAction(["delete-sub", subRow.modelData.id])
                    }
                  }
                }
              }
            }
          }

          // -------------------- TAB 3: ЛОГИ --------------------
          ListView {
            anchors.fill: parent
            visible: root.activeTab === 3
            clip: true
            spacing: Style.space(2)
            model: root.logsList

            delegate: Text {
              required property string modelData
              width: ListView.view.width
              text: modelData
              textFormat: Text.PlainText
              color: modelData.indexOf("ERROR") !== -1
                ? Color.urgent
                : (modelData.indexOf("[xray]") === 0 ? Color.accent : root.foreground)
              font.family: root.fontFamily
              font.pixelSize: Style.font.caption
              wrapMode: Text.WrapAnywhere
            }
          }

          // -------------------- TAB 4: НАСТРОЙКИ --------------------
          Column {
            anchors.fill: parent
            visible: root.activeTab === 4
            spacing: Style.space(8)

            Repeater {
              model: [
                { title: "Режим работы", value: root.runMode, action: "cycle-mode", clickable: true },
                { title: "Прокси-ядро", value: root.coreEngine + " (Auto / sing-box / xray)", action: "cycle-engine", clickable: true },
                { title: "Маршрутизация", value: root.routingPreset, action: "cycle-routing", clickable: true },
                { title: "Поддержка IPv6", value: root.ipv6Enabled ? "Включена" : "Выключена", action: "toggle-ipv6", clickable: true },
                { title: "TUN интерфейс", value: root.tunInterface, action: "", clickable: false },
                { title: "Локальный прокси", value: "127.0.0.1:" + root.mixedPort, action: "", clickable: false },
                { title: "Удалённый DNS", value: root.remoteDns, action: "", clickable: false }
              ]

              delegate: Rectangle {
                id: setRow
                required property var modelData
                readonly property bool isHovered: setRowMouse.containsMouse && modelData.clickable

                width: parent.width
                height: root.rowHeight
                radius: root.cornerRadius
                color: isHovered ? root.selectedBackground : Util.alpha(root.foreground, 0.05)
                border.width: isHovered ? Math.max(1, Style.space(2)) : 0
                border.color: Color.accent

                Row {
                  anchors.fill: parent
                  anchors.leftMargin: Style.space(16)
                  anchors.rightMargin: Style.space(16)

                  Text {
                    width: parent.width * 0.42
                    text: setRow.modelData.title
                    color: setRow.isHovered ? root.selectedText : root.foreground
                    font.family: root.fontFamily
                    font.pixelSize: Style.font.title
                    anchors.verticalCenter: parent.verticalCenter
                  }

                  Text {
                    width: parent.width * 0.55
                    text: setRow.modelData.value + (setRow.modelData.clickable ? "   ⇄" : "")
                    color: setRow.modelData.clickable
                      ? (setRow.isHovered ? root.selectedText : Color.accent)
                      : root.foreground
                    opacity: setRow.modelData.clickable ? 1.0 : 0.65
                    font.family: root.fontFamily
                    font.pixelSize: Style.font.title
                    font.bold: setRow.modelData.clickable
                    horizontalAlignment: Text.AlignRight
                    anchors.verticalCenter: parent.verticalCenter
                  }
                }

                MouseArea {
                  id: setRowMouse
                  anchors.fill: parent
                  hoverEnabled: setRow.modelData.clickable
                  cursorShape: setRow.modelData.clickable ? Qt.PointingHandCursor : Qt.ArrowCursor
                  onClicked: {
                    if (setRow.modelData.clickable) root.runAction([setRow.modelData.action])
                  }
                }
              }
            }
          }

          // -------------------- MODAL LINK INPUT OVERLAY --------------------
          Rectangle {
            visible: root.inputDialogOpen
            anchors.fill: parent
            radius: root.cornerRadius
            color: root.scrim

            MouseArea { anchors.fill: parent; onClicked: root.inputDialogOpen = false }

            Rectangle {
              width: Math.min(parent.width - Style.space(40), Style.space(620))
              height: Style.space(170)
              radius: root.cornerRadius
              anchors.centerIn: parent
              color: root.background
              border.width: Math.max(2, Style.space(2))
              border.color: Color.accent

              MouseArea { anchors.fill: parent; onClicked: {} }

              Column {
                anchors.fill: parent
                anchors.margins: Style.space(18)
                spacing: Style.space(12)

                Text {
                  text: "Добавить VPN-ссылку или URL подписки (vless://, hy2://, happ://add/..., https://...)"
                  color: root.foreground
                  font.family: root.fontFamily
                  font.pixelSize: Style.font.body
                  font.bold: true
                }

                Rectangle {
                  width: parent.width
                  height: Style.space(42)
                  radius: root.cornerRadius
                  color: Util.alpha(root.foreground, 0.08)
                  border.width: 1
                  border.color: Color.accent

                  Text {
                    anchors.fill: parent
                    anchors.leftMargin: Style.space(12)
                    anchors.rightMargin: Style.space(12)
                    verticalAlignment: Text.AlignVCenter
                    text: root.inputDialogText || "Нажмите Ctrl+V для вставки из буфера или введите ссылку…"
                    color: root.foreground
                    opacity: root.inputDialogText ? 1.0 : 0.55
                    font.family: root.fontFamily
                    font.pixelSize: Style.font.body
                    elide: Text.ElideLeft
                  }
                }

                Row {
                  anchors.right: parent.right
                  spacing: Style.space(10)

                  Rectangle {
                    width: Style.space(155)
                    height: Style.space(36)
                    radius: root.cornerRadius
                    color: clipModalMouse.containsMouse ? root.selectedBackground : Util.alpha(root.foreground, 0.10)
                    border.width: clipModalMouse.containsMouse ? 1 : 0
                    border.color: Color.accent

                    Text {
                      anchors.centerIn: parent
                      text: "Вставить из буфера"
                      color: clipModalMouse.containsMouse ? root.selectedText : root.foreground
                      font.family: root.fontFamily
                      font.pixelSize: Style.font.body
                    }

                    MouseArea {
                      id: clipModalMouse
                      anchors.fill: parent
                      hoverEnabled: true
                      cursorShape: Qt.PointingHandCursor
                      onClicked: {
                        root.inputDialogOpen = false
                        root.runAction(["import-clipboard"], "Импорт из буфера обмена...")
                      }
                    }
                  }

                  Rectangle {
                    width: Style.space(115)
                    height: Style.space(36)
                    radius: root.cornerRadius
                    color: okModalMouse.containsMouse ? root.selectedBackground : Util.alpha(Color.accent, 0.25)
                    border.width: 1
                    border.color: Color.accent

                    Text {
                      anchors.centerIn: parent
                      text: "Добавить"
                      color: okModalMouse.containsMouse ? root.selectedText : root.foreground
                      font.family: root.fontFamily
                      font.pixelSize: Style.font.body
                      font.bold: true
                    }

                    MouseArea {
                      id: okModalMouse
                      anchors.fill: parent
                      hoverEnabled: true
                      cursorShape: Qt.PointingHandCursor
                      onClicked: {
                        var val = String(root.inputDialogText || "").trim()
                        root.inputDialogOpen = false
                        if (val.length > 0) root.runAction(["import", val], "Импортируем ссылку...")
                      }
                    }
                  }
                }
              }
            }
          }
        }

        // ==================== FOOTER STATUS BAR ====================
        Item {
          width: parent.width
          height: Style.space(22)

          Text {
            anchors.left: parent.left
            anchors.verticalCenter: parent.verticalCenter
            text: root.statusMessage
            color: Color.accent
            font.family: root.fontFamily
            font.pixelSize: Style.font.caption
          }

          Text {
            anchors.right: parent.right
            anchors.verticalCenter: parent.verticalCenter
            text: "Super+Alt+O / Esc: закрыть  •  Space: старт/стоп  •  ◀/▶: сервер  •  1-5: вкладки"
            color: root.foreground
            opacity: 0.5
            font.family: root.fontFamily
            font.pixelSize: Style.font.caption
          }
        }
      }
    }
  }
}
