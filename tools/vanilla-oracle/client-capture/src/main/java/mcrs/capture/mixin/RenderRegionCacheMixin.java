package mcrs.capture.mixin;

import mcrs.capture.TintLog;
import net.minecraft.client.multiplayer.ClientLevel;
import net.minecraft.client.renderer.chunk.RenderRegionCache;
import net.minecraft.client.renderer.chunk.RenderSectionRegion;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;

@Mixin(RenderRegionCache.class)
abstract class RenderRegionCacheMixin {
	@Inject(method = "createRegion", at = @At("RETURN"))
	private void mcrs$logRequest(ClientLevel level, long section, CallbackInfoReturnable<RenderSectionRegion> cir) {
		TintLog.request(level, section, cir.getReturnValue());
	}
}
