package mcrs.capture.mixin;

import com.mojang.blaze3d.vertex.QuadInstance;
import com.mojang.blaze3d.vertex.SectionBufferBuilder;
import mcrs.capture.TintLog;
import net.minecraft.client.resources.model.geometry.BakedQuad;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

@Mixin(SectionBufferBuilder.class)
abstract class SectionBufferBuilderMixin {
	@Inject(
		method = "addQuad(FFFLnet/minecraft/client/resources/model/geometry/BakedQuad;Lcom/mojang/blaze3d/vertex/QuadInstance;)V",
		at = @At("HEAD")
	)
	private void mcrs$logBlockFace(float x, float y, float z, BakedQuad quad, QuadInstance instance, CallbackInfo ci) {
		TintLog.face(x, y, z, quad, instance.getColor(), false);
	}

	@Inject(method = "addFluidQuad", at = @At("HEAD"))
	private void mcrs$logFluidFace(
		float x, float y, float z, BakedQuad quad, int color, int brightness, int lightCoords, CallbackInfo ci
	) {
		TintLog.face(x, y, z, quad, color, true);
	}
}
