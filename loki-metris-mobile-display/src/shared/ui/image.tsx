import type { Size, StyleProp, ViewStyle } from "nsh";
import { LocalImage } from "loki-metris-mobile-display/native";
import { useCyberMotion, type MotionProps } from "./effects";

interface CyberImageProps extends MotionProps {
  src: string;
  style?: StyleProp<ViewStyle>;
  testID?: string;
  accessibilityLabel?: string;
  onLoad?: (event: { size: Size }) => void;
  onError?: (event: { message: string }) => void;
}

// NSH 组件持有资源和播放时钟，TSX 只传递当前的动效许可与加载结果。
export function CyberImage(props: CyberImageProps) {
  const active = useCyberMotion(props);
  return <LocalImage source={props.src} active={active()} style={props.style}
    testID={props.testID} accessibilityLabel={props.accessibilityLabel}
    onReady={({ width, height }) => props.onLoad?.({ size: { width, height } })}
    onFailed={({ message }) => props.onError?.({ message })} />;
}
