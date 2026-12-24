// SPDX-License-Identifier: MIT

#include "ArchVizReticle.h"

#include "Engine/Texture2D.h"
#include "TextureResource.h"

namespace
{
	/** A circle's disk, or with a width its stroke, in pixels of 720 lines. */
	struct FShape
	{
		double Inner;
		double Outer;
		FColor Color;
		double Opacity;
	};

	constexpr double Black = 0.45;
	/** The app's selection blue. */
	const FColor Blue(0x00, 0x8c, 0xff);

	/** Black under white, so the ring shows on a light wall and on a dark one. */
	const FShape OpenRing[] = {
		{ 4.25, 7.75, FColor::Black, Black },
		{ 5.25, 6.75, FColor::White, 1 },
	};
	const FShape SolidDot[] = {
		{ 0, 8, FColor::Black, Black },
		{ 0, 6, Blue, 1 },
		{ 5.25, 6.75, FColor::White, 1 },
	};
	constexpr double Reach = 8;
	constexpr int32 Samples = 4;
}

UTexture2D* ArchViz::MakeReticle(bool bSolid, float Scale)
{
	const TArrayView<const FShape> Shapes =
		bSolid ? TArrayView<const FShape>(SolidDot) : TArrayView<const FShape>(OpenRing);
	const int32 Size = 2 * FMath::CeilToInt32(Reach * Scale + 1);
	TArray<FColor> Pixels;
	Pixels.Reserve(Size * Size);
	for (int32 Y = 0; Y < Size; ++Y)
	{
		for (int32 X = 0; X < Size; ++X)
		{
			// The shapes over each other at each sample, color times opacity.
			double R = 0, G = 0, B = 0, A = 0;
			for (int32 S = 0; S < Samples * Samples; ++S)
			{
				const double At = FVector2D(X + (S % Samples + 0.5) / Samples - Size / 2.0,
					Y + (S / Samples + 0.5) / Samples - Size / 2.0).Size() / Scale;
				double SR = 0, SG = 0, SB = 0, SA = 0;
				for (const FShape& Shape : Shapes)
				{
					if (At >= Shape.Inner && At <= Shape.Outer)
					{
						const double Over = Shape.Opacity;
						SR = Shape.Color.R * Over + SR * (1 - Over);
						SG = Shape.Color.G * Over + SG * (1 - Over);
						SB = Shape.Color.B * Over + SB * (1 - Over);
						SA = Over + SA * (1 - Over);
					}
				}
				R += SR;
				G += SG;
				B += SB;
				A += SA;
			}
			const auto Byte = [](double Value) { return static_cast<uint8>(FMath::Clamp(Value + 0.5, 0.0, 255.0)); };
			Pixels.Add(A > 0 ? FColor(Byte(R / A), Byte(G / A), Byte(B / A), Byte(255 * A / (Samples * Samples)))
							 : FColor(0, 0, 0, 0));
		}
	}
	UTexture2D* Out = UTexture2D::CreateTransient(Size, Size, PF_B8G8R8A8);
	if (Out)
	{
		FTexture2DMipMap& Mip = Out->GetPlatformData()->Mips[0];
		FMemory::Memcpy(Mip.BulkData.Lock(LOCK_READ_WRITE), Pixels.GetData(), Pixels.Num() * sizeof(FColor));
		Mip.BulkData.Unlock();
		Out->Filter = TF_Nearest;
		Out->UpdateResource();
	}
	return Out;
}
