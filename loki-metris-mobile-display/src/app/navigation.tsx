import { Canvas, Text, View, type Accessor } from "nsh";
import { Tab, Tabs } from "nsh/base";
import { usePressFeedback } from "../shared/ui/effects";
import { RemoteTarget } from "../shared/ui/remote-focus";
import { cyberAlpha, cyberColors as color } from "../shared/ui/theme";

// 应用的两个页面：展示台与设置
export type DisplayPage = "panel" | "settings";

/** 导航图标在 NSH Canvas 内按当前尺寸绘制。 */
// 菜单图标：用画布绘制，选中与否决定着色
function MenuIcon(props: { page: DisplayPage; selected: boolean }) {
  // 返回 21x21 的画布，draw 回调拿到绘图上下文与实际尺寸
  return <Canvas accessible={false} style={{ width: 21, height: 21 }} draw={(cx, { width: w, height: h }) => {
    // 选中用高亮色，未选中用弱化色
    const tint = props.selected ? color.onSecondaryContainer : color.muted;
    // 填充、描边同色，线宽 1.8，端点圆角
    cx.fillStyle = tint; cx.strokeStyle = tint; cx.lineWidth = 1.8; cx.lineCap = "round";
    // 展示台图标：2x2 圆角方块网格
    if (props.page === "panel") {
      // 方块间距与单个方块边长
      const gap = 3.5, cell = (w - gap) / 2;
      for (let x = 0; x < 2; x++) for (let y = 0; y < 2; y++) {
        // 圆角半径 2 的实心方块
        cx.beginPath(); cx.roundRect(x * (cell + gap), y * (cell + gap), cell, cell, 2); cx.fill();
      }
    // 否则分支
    } else {
      // 设置图标：三条横线，每条带一个滑块圆点
      for (let row = 0; row < 3; row++) {
        // 行的纵坐标；中间一行的滑块偏右，其余偏左
        const y = h * (0.2 + row * 0.3), x = w * (row === 1 ? 0.68 : 0.32);
        cx.beginPath(); cx.moveTo(0, y); cx.lineTo(w, y); cx.stroke();
        cx.beginPath(); cx.arc(x, y, 3, 0, Math.PI * 2); cx.fill();
      }
    }
  }} />;
}

// 品牌标志：青色圆角底板上画一个直角折线加圆点
function BrandMark() {
  // 38x38 的圆角底板，内边距 10 给画布留出空间
  return <View accessible={false} style={{ width: 38, height: 38, borderRadius: 10, backgroundColor: color.cyan, padding: 10 }}>
    <Canvas style={{ flex: 1 }} draw={(cx, { width: w, height: h }) => {
      // 使用底板上的前景色，线宽 3，圆角端点
      cx.strokeStyle = color.onPrimary; cx.fillStyle = color.onPrimary; cx.lineWidth = 3; cx.lineCap = "round";
      // 画 L 形折线：自左上向下再向右
      cx.beginPath(); cx.moveTo(0, 0); cx.lineTo(0, h); cx.lineTo(w, h); cx.stroke();
      // 在右上角画一个实心圆点
      cx.beginPath(); cx.arc(w, 2.5, 2.5, 0, Math.PI * 2); cx.fill();
    }} />
  </View>;
}

interface NavigationProps {
  placement: "side" | "bottom";
  selected: Accessor<DisplayPage>;
  onSelect: (page: DisplayPage) => void;
}

/** NSH 持有标签的焦点与选中语义，电视遥控保留跨区域方向导航。 */
function NavigationTab(props: NavigationProps & { page: DisplayPage }) {
  const side = props.placement === "side";
  const id = "menu-" + props.page;
  const selected = () => props.selected() === props.page;
  const select = () => props.onSelect(props.page);
  const feedback = usePressFeedback();
  return <RemoteTarget id={id} activate={select} radius={16}
    style={side ? { width: 80, height: 68, marginBottom: 12 } : { flex: 1, height: 68 }}>
    <Tab testID={id} selected={selected()} onPress={select}
      style={{ flex: 1, alignItems: "center", justifyContent: "center", gap: 4,
        borderRadius: 16, ...feedback.transition() }}
      activeStyle={feedback.pressed()}
      focusVisibleStyle={{ outlineWidth: 2, outlineOffset: -2, outlineColor: color.cyan }}>
      <View style={{ width: side ? 56 : 64, height: 32, borderRadius: 16,
        alignItems: "center", justifyContent: "center", backgroundColor: selected() ? color.primaryContainer : "transparent" }}>
        <MenuIcon page={props.page} selected={selected()} />
      </View>
      <Text style={{ color: selected() ? color.violet : color.muted, fontSize: side ? 12 : 11,
        lineHeight: 16, fontWeight: "500" }}>{props.page === "panel" ? "展示台" : "设置"}</Text>
    </Tab>
  </RemoteTarget>;
}

/** 底栏使用左右键，侧栏使用上下键。切页保留原有 Tab，避免键盘焦点随选中状态重建。 */
export function CyberNavigation(props: NavigationProps) {
  const side = props.placement === "side";
  return <Tabs testID={side ? "nav-side" : "nav-bottom"} orientation={side ? "vertical" : "horizontal"}
    accessibilityLabel="主导航" style={side
      ? { width: 104, height: "100%", alignItems: "center", paddingTop: 16 }
      : { width: "100%", height: 68, flexDirection: "row", backgroundColor: cyberAlpha(color.surface, 0.97), alignItems: "center" }}>
    {side ? <View style={{ marginBottom: 30 }}><BrandMark /></View> : null}
    <NavigationTab {...props} page="panel" />
    <NavigationTab {...props} page="settings" />
  </Tabs>;
}
